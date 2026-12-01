---
sdd_cut_archetype: module
sdd_spec_id: SPEC-scenario_schema
sdd_level: COMPONENT
sdd_implements: scenario_schema
---

# Design Specification: `scenario_schema`

## 1. Overview, Problem Statement & Operational Flows

### 1.1 Overview
`scenario_schema` (`crates/scenario_schema`) is the authoritative scenario-pack format, safe data-only loader, and validator for every playable campaign and community mod in `open-hex`—from built-in scenarios such as the European/Atlantic Theater to user-authored `.openhex` archives.

In the finished product, `scenario_schema` serves as the single entry point between declarative campaign data on disk or in the browser and the simulation/rendering stack:
* **Modders & content authors** author declarative JSON/TOML campaign packs (hex maps, seasonal weather zones, 3-tier `Side -> MajorPower -> MinorNation` hierarchies, command trees, LLM staff-cycle topologies, unit definitions, starting OOBs, industrial/convoy/R&D tables, declarative diplomatic events, and optional PNG sprite-atlas overrides) and verify or package them into reproducible `.openhex` archives using the `open-hex-scenario` CLI.
* **The simulation engine (`sim_core`, `turn_engine`, `standard_ai`) and WebAssembly runtime (`wasm_bridge`)** ingest unpacked directories (native/CLI) or `.openhex` byte buffers (browser/Node) exclusively through `scenario_schema`, receiving a statically validated `ScenarioBundle` ready for `WorldState` initialization and a deterministic SHA-256 `scenario_bundle_hash` used by `match_protocol` to guarantee scenario parity across PBEM exchanges and action-only replays.
* **The browser renderer (`map_renderer`)** receives validated `AssetManifest` descriptors (exported as JSON Schemas and TypeScript DTOs via `packages/protocol-types`) alongside verified PNG atlas blobs, falling back to procedural NATO counters whenever no overrides are supplied.

Because `scenario_schema` is the leaf dependency (`Depends on: None`) of the monorepo, this component also establishes the root Cargo workspace (`Cargo.toml`, `rust-toolchain.toml`, `.cargo/config.toml`) and the initial `crates/xtask` -> `packages/protocol-types` codegen pipeline emitting `AssetManifest` and `PROTOCOL_ABI_VERSION`.

### 1.2 Problem Statement
Downstream simulation, WebAssembly, rendering, and AI orchestration cuts require a single authoritative scenario ingestion boundary that eliminates four failure classes before `WorldState` instantiation:

1. **Cross-Platform Hash & Loader Drift (`CINV-1`, `RSK-060`, `RSK-086`):** Play-by-email (PBEM) turn bundles and action-only replays verify scenario parity solely via `scenario_bundle_hash`. Hashing raw `.zip` bytes or unnormalized filesystem inputs fails across OSes (zip timestamps, `\` vs. `/` separators, JSON vs. TOML formatting, directory vs. archive loading) and breaks PBEM compatibility whenever a player installs local cosmetic PNG art overrides.
2. **Unsafe or Unbounded Mod Ingestion (`CINV-3`, `CINV-5`, `RSK-052`, `RSK-123`):** Trusted-mod scenario loading inside a 32-bit `wasm32-unknown-unknown` linear memory (`panic = "abort"`) must reject non-JSON/TOML formats (YAML, scripts), unknown fields (including accidental `baseUrl`/credential keys), non-portable or escaping relative paths (`..`, leading `/`, `\`, `:`, zip symlinks), oversized archives or sparse-grid allocations (`> 64 MiB` total decompressed, `> 1,024` entries, `> 65,536` hexes), `.svg` overrides, and invalid-header or oversized (`> 4096x4096`) PNGs deterministically via fallible `Result` boundaries.
3. **Malformed Domain Topology Before Simulation (`CINV-6`, `RSK-041`, `RSK-051`):** Invalid hex coordinates, asymmetric hex-edge terrain features, cyclic command or LLM staff-cycle trees, Minor Nation command structures, multi-unit starting hex collisions, or broken OOB/convoy/event references would corrupt `sim_core` invariants or panic downstream planners if not caught statically at load time.
4. **Build Target & Cross-Language DTO Contamination (`RSK-039`, `RSK-079`, `RSK-124`, `RSK-126`, `RSK-127`, `RSK-136`):** Without strict Cargo feature isolation (`resolver = "2"`, `default = []`, `cli`-gated binary, `codegen`-gated `schemars`/`ts-rs` isolated to `crates/xtask`) and pure-Rust `.zip` decoding (zero C `-sys` crates), `wasm32-unknown-unknown` builds break or pull unwanted native/codegen crates, and TypeScript consumers drift from Rust DTOs.

### 1.3 Measurable Goals

| Goal ID | Objective | Measurable Acceptance Criterion |
| :--- | :--- | :--- |
| **G-1** | **Cross-Platform Canonical Determinism (`CINV-1`, `RSK-060`, `RSK-086`)** | Loading identical gameplay data from an unpacked directory, a `.openhex` archive, JSON vs. TOML domain files, or packs with differing `AssetManifest` PNG overrides produces bit-identical `ScenarioBundle` gameplay structures and SHA-256 `scenario_bundle_hash` values across Windows `x86_64`, Linux `x86_64`, and `wasm32-unknown-unknown` (`wasm-bindgen-test` on Node 22 LTS). |
| **G-2** | **Strict Declarative Validation & Containment (`CINV-3`, `CINV-5`, `RSK-050`, `RSK-052`, `RSK-077`, `RSK-145`)** | 100% of malformed or policy-violating inputs—YAML files, unreferenced stray pack files, unknown fields (`#[serde(deny_unknown_fields)]`, including `baseUrl`/credential keys), mismatched exact-match `schema_version`/`ruleset_version`/`canonical_hash_version`, `asset_manifest_version` major `!= 1`, escaping or non-portable paths (`..`, leading `/`, `\`, `:`, symlinks), archive byte/entry or sparse-grid cell cap breaches, `.svg` overrides, and invalid-signature or `> 4096x4096` `IHDR` PNGs—return structured typed errors with zero code execution and zero panics. |
| **G-3** | **Static Structural & Referential Graph Integrity (`CINV-6`, `RSK-041`, `RSK-051`)** | 100% of out-of-bounds coordinates, asymmetric hex edges, invalid 3-tier `Side -> MajorPower -> MinorNation` links, Minor Nation command trees, cyclic command or staff-cycle DAGs, topology bound violations (`max_llm_major_powers`, `max_theaters_per_power`, `D_max`), multi-unit starting hex collisions, invalid `MaterialId` slugs, and dangling OOB/convoy/weather/tech/event references are rejected with field-level diagnostics prior to `WorldState` construction. |
| **G-4** | **Pure-Rust Panic-Free `wasm32` Build & Feature Isolation (`RSK-039`, `RSK-079`, `RSK-123`, `RSK-124`, `RSK-127`)** | `crates/scenario_schema` (`default = []`) compiles cleanly to `wasm32-unknown-unknown` with zero C `-sys` dependencies, zero `schemars`/`ts-rs` codegen crates, zero `cli` binary/filesystem dependencies, and passes `#![deny(clippy::panic, clippy::unwrap_used, clippy::expect_used)]` across all library/FFI production paths. |
| **G-5** | **CLI Validator & Reproducible `.openhex` Packager (`RSK-060`, `RSK-127`, `RSK-131`)** | `open-hex-scenario` (`--features cli`) validates directories and `.openhex` archives with field-level text or JSON diagnostics and deterministic exit codes (`0` valid, `2` validation/version error, `3` I/O/usage error), and packs unpacked directories into byte-identical `.openhex` archives regardless of host OS timestamps or filesystem ordering. |
| **G-6** | **Workspace & Step 2 Codegen Bootstrap (`RSK-078`, `RSK-079`, `RSK-124`, `RSK-126`, `RSK-136`)** | Root `Cargo.toml` (`resolver = "2"`, `default-members` excluding `crates/xtask`), `rust-toolchain.toml`, `.cargo/config.toml`, `crates/xtask`, and `packages/protocol-types` emit `AssetManifest` JSON Schema + ESM `.ts` bindings (`TS_RS_IMPORT_EXTENSION = ".js"`) and deterministic `PROTOCOL_ABI_VERSION`, verified by `cargo run -p xtask -- check`. |

### 1.4 Critical User Journey (CUJ) Operational Matrix

| CUJ ID / Flow | CLI Invocation | Disk State Transition | Exit / Error Behavior |
| :--- | :--- | :--- | :--- |
| **CUJ-1: Validate Unpacked Scenario Directory** | `cargo run -p scenario_schema --features cli -- validate <dir> [--format text\|json]` | Read-only. Reads `scenario.toml` or `scenario.json`, registered `.json`/`.toml` domain files, optional `assets` manifest, and PNG headers under `<dir>`. Zero files written. | Exit `0` on valid pack (prints `scenario_id`, exact version headers, canonical `scenario_bundle_hash`, and any non-fatal compatible-major unknown-sprite-key warnings). Exit `2` on schema/version/asset/graph error with structured field-level diagnostics. Exit `3` on unreadable path or CLI argument error. |
| **CUJ-2: Validate Packed `.openhex` Archive** | `cargo run -p scenario_schema --features cli -- validate <pack.openhex> [--format text\|json]` | Read-only. Streams archive via pure-Rust `zip` + `flate2/rust_backend` enforcing pre-allocation caps, path containment, and stray-file checks. Zero temporary files written to disk. | Exit `0` with identical `scenario_bundle_hash` to CUJ-1 on the equivalent unpacked pack. Exit `2` on archive-limit breach, path escape, symlink, or schema/asset error. Exit `3` on I/O failure. |
| **CUJ-3: Reject Policy-Violating or Version-Mismatched Pack** | `cargo run -p scenario_schema --features cli -- validate <bad_pack> --format json` | Read-only. Fails fast during archive/path/version/deserialization/PNG-header/graph checks without allocating unbounded buffers or executing scripts. | Exit `2`; emits deterministic JSON error payload containing `error_code` (`VERSION_MISMATCH`, `PATH_ESCAPE`, `ARCHIVE_LIMIT`, `FORBIDDEN_FORMAT`, `UNKNOWN_FIELD`, `INVALID_PNG`, `GRAPH_VIOLATION`, etc.), file path, field path, and message. |
| **CUJ-4: Build Reproducible `.openhex` Archive** | `cargo run -p scenario_schema --features cli -- pack <dir> --out <pack.openhex>` | Reads and validates `<dir>` first; if valid, writes canonical `.openhex` zip archive to `<pack.openhex>` (atomic temp-file + rename in target directory; sorted forward-slash entry paths, fixed DOS timestamp `1980-01-01 00:00:00`, normalized `0644` permissions, fixed Deflate level). Never writes `<pack.openhex>` on validation failure. | Exit `0` (prints output path, entry count, byte size, and canonical `scenario_bundle_hash`). Exit `2` if `<dir>` fails validation (output untouched). Exit `3` if output directory is unwritable or input path missing. |
| **CUJ-5: Generate & Drift-Check `packages/protocol-types`** | `cargo run -p xtask -- codegen` and `cargo run -p xtask -- check` | `codegen`: regenerates JSON Schemas, `.ts` DTOs (with `.js` ESM imports), `index.ts`, and `PROTOCOL_ABI_VERSION` in `crates/scenario_schema/src/protocol_abi.rs` and `packages/protocol-types/generated/`. `check`: read-only comparison of in-memory generated output against committed files. | `codegen`: Exit `0` on clean write; non-zero on write error. `check`: Exit `0` when zero drift exists; Exit `1` listing drifted file paths so CI/developers run `codegen`. |
| **CUJ-6: Programmatic Library Load (Native & `wasm32`)** | `cargo test` (`default-members`), `cargo test -p scenario_schema --features cli`, and `cargo test --target wasm32-unknown-unknown -p scenario_schema` | Read-only in memory (`load_from_zip_bytes(&[u8]) -> Result<LoadedScenario, ScenarioError>` on all targets; `load_from_dir(&Path)` gated to `cfg(not(target_arch = "wasm32"))`). | Returns `Ok(LoadedScenario { bundle, bundle_hash, asset_blobs, warnings })` or typed `Err(ScenarioError)` with zero panics (`panic = "abort"` safe on `wasm32`). Native and `wasm32` tests assert identical `bundle_hash`. |

---

## 2. Architecture, Interface Schemas & System Invariants

### 2.1 High-Level Architecture & Ingestion Pipeline

`crates/scenario_schema` exposes a target-agnostic pure-Rust ingestion pipeline shared identically by native directory loads (`cfg(not(target_arch = "wasm32"))`), native `.openhex` archive loads, and WebAssembly `Uint8Array` `.openhex` loads (`wasm_bridge`, `RSK-128`).

```mermaid
flowchart LR
    Dir["Unpacked Directory<br/>(native cfg only)"] --> Source["PackSource<br/>(Normalized RelPath -> Bytes,<br/>caps & symlink check)"]
    Zip[".openhex / .zip Bytes<br/>(native + wasm32,<br/>zip + flate2 rust_backend)"] --> Source
    Source --> Manifest["1. Manifest & Version Gate<br/>(scenario.toml XOR scenario.json,<br/>exact schema/ruleset/hash versions,<br/>stray-file rejection)"]
    Manifest --> Parse["2. Domain Deserialization<br/>(.json / .toml only,<br/>deny_unknown_fields,<br/>sparse -> dense HexDef expansion)"]
    Parse --> Validate["3. Static Graph & Asset Validation<br/>(odd-q edges, 3-tier factions,<br/>acyclic trees/roles, MaterialId,<br/>OOB conservation, PNG IHDR)"]
    Validate --> Hash["4. Canonical Hasher<br/>(streaming compact JSON over<br/>gameplay-only borrow struct -> SHA-256)"]
    Hash --> Out["LoadedScenario<br/>(ScenarioBundle, ScenarioBundleHash,<br/>Option&lt;ValidatedAssets&gt;, warnings)"]
    Out --> Sim["sim_core / turn_engine / wasm_bridge"]
    Out --> Render["AssetManifest + PNG blobs -> map_renderer"]
```

**Workspace & Feature Topology (`RSK-039`, `RSK-079`, `RSK-124`, `RSK-127`, `RSK-136`):**
* Root `Cargo.toml` sets `[workspace] resolver = "2"` and `default-members = ["crates/scenario_schema"]` (explicitly excluding `crates/xtask` so `codegen` crates never unify into default or `wasm32` builds).
* `crates/scenario_schema/Cargo.toml` sets `default = []`:
  * Default library build (`wasm32`-clean): `serde`, `serde_json`, `toml`, `sha2`, `thiserror`, `zip` (`default-features = false, features = ["deflate-flate2"]`), `flate2` (`default-features = false, features = ["rust_backend"]`). Zero C `-sys` crates, zero `schemars`/`ts-rs`, zero `clap`.
  * `codegen` feature (opt-in, enabled solely by `crates/xtask`): `schemars`, `ts-rs`.
  * `cli` feature (opt-in, gating `[[bin]] name = "open-hex-scenario"` via `required-features = ["cli"]`): native-only `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]` `clap` (`optional = true`).
* `crates/scenario_schema/src/lib.rs` enforces `#![deny(clippy::panic, clippy::unwrap_used, clippy::expect_used)]` across all non-test code (`RSK-123`).

### 2.2 Public Library, CLI & Codegen Interfaces

#### Rust Library API (`crates/scenario_schema`)
```rust
pub const SCHEMA_VERSION: &str = "1.0";
pub const RULESET_VERSION: &str = "1.0";
pub const CANONICAL_HASH_VERSION: &str = "1.0";
pub const SUPPORTED_ASSET_MANIFEST_MAJOR: u16 = 1;
pub const DEFAULT_MATERIAL_ID: &str = "raw_materials";

/// Deterministic fingerprint emitted by `crates/xtask` into `src/protocol_abi.rs`.
pub use crate::protocol_abi::PROTOCOL_ABI_VERSION;

/// Pre-allocation containment constants (`RSK-052`, v1 streamlined set).
pub const MAX_ARCHIVE_ENTRIES: usize = 1_024;
pub const MAX_TOTAL_DECOMPRESSED_BYTES: u64 = 64 * 1024 * 1024; // 64 MiB
pub const MAX_SINGLE_FILE_BYTES: u64 = 16 * 1024 * 1024;        // 16 MiB
pub const MAX_HEX_COUNT: usize = 65_536;
pub const MAX_PNG_DIMENSION: u32 = 4_096;
pub const MAX_EVENT_CONDITION_DEPTH: u8 = 8;

/// Target-agnostic loader (native + wasm32).
pub fn load_from_zip_bytes(bytes: &[u8]) -> Result<LoadedScenario, ScenarioError>;

/// Native-only unpacked directory loader.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_from_dir(root: &std::path::Path) -> Result<LoadedScenario, ScenarioError>;

/// Pure canonical SHA-256 hash over gameplay structures only (excludes assets).
pub fn compute_bundle_hash(bundle: &ScenarioBundle) -> Result<ScenarioBundleHash, ScenarioError>;

/// Reproducible `.openhex` pack builder (validates directory first, writes atomically).
#[cfg(feature = "cli")]
pub fn pack_dir_to_openhex(
    dir: &std::path::Path,
    out_path: &std::path::Path,
) -> Result<PackSummary, ScenarioError>;
```

#### CLI Interface (`open-hex-scenario`, `--features cli`)
* `open-hex-scenario validate <PATH> [--format text|json]` — auto-detects directory vs. `.openhex`/`.zip` file; exits `0` (valid), `2` (validation/version/asset/graph error), or `3` (I/O or CLI usage error).
* `open-hex-scenario pack <DIR> --out <FILE.openhex> [--format text|json]` — validates `<DIR>` via `load_from_dir`, then writes a reproducible `.openhex` archive via temp-file + atomic rename with lexicographically sorted forward-slash entry paths, fixed DOS timestamp `1980-01-01 00:00:00`, normalized `0644` Unix permissions, and fixed Deflate level `6`.

#### Build Pipeline Step 2 Interface (`crates/xtask` -> `packages/protocol-types`)
* `cargo run -p xtask -- codegen`:
  1. Exports `AssetManifest` JSON Schema Draft 2020-12 (`schemars`) -> `packages/protocol-types/generated/schemas/AssetManifest.schema.json`.
  2. Exports `AssetManifest` TypeScript DTOs (`ts-rs` with `TS_RS_IMPORT_EXTENSION = ".js"` in `.cargo/config.toml` `[env]`) -> `packages/protocol-types/generated/ts/`.
  3. Computes deterministic `PROTOCOL_ABI_VERSION` = lowercase hex SHA-256 over `"open-hex:protocol-abi:v1\0"` concatenated with the sorted `(relative_path, file_bytes)` pairs of all generated JSON schemas and TypeScript files.
  4. Emits `PROTOCOL_ABI_VERSION` into both `crates/scenario_schema/src/protocol_abi.rs` and `packages/protocol-types/generated/ts/protocol_abi.ts`, plus barrel `packages/protocol-types/generated/ts/index.ts`.
* `cargo run -p xtask -- check`: generates all outputs into memory and compares byte-for-byte against committed files, exiting `1` on any diff (`RSK-126`).
* Committed `packages/protocol-types/package.json` exposes ESM `"exports"` for `"."` (`./generated/ts/index.ts` or compiled JS) and `"./schemas/*"` (`./generated/schemas/*`) (`RSK-136`).

### 2.3 Core Data Models & File Layout

All deserialized structs carry `#[serde(deny_unknown_fields)]`, use zero raw floating-point fields (`f32`/`f64`) and zero platform-width integers (`usize`/`isize`), and store associative collections exclusively in `BTreeMap` / `BTreeSet` (`CINV-1`, `RSK-077`).

#### Pack Layout & Root Manifest (`scenario.toml` XOR `scenario.json`)
A valid pack contains either `scenario.toml` or `scenario.json` at archive root (never both). Every other file in the pack must be registered under `files` or referenced as a `.png` atlas inside the optional `assets` manifest; any unreferenced stray file is rejected.

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioManifest {
    pub scenario_id: String,               // slug: ^[a-z][a-z0-9_-]{1,63}$
    pub display_name: String,
    pub schema_version: String,            // exact match: "1.0"
    pub ruleset_version: String,           // exact match: "1.0"
    pub canonical_hash_version: String,    // exact match: "1.0"
    #[serde(default)]
    pub license: Option<String>,           // optional plain metadata (v1 simplification)
    #[serde(default)]
    pub attribution: Option<String>,       // optional plain metadata (v1 simplification)
    pub calendar: CalendarSpec,            // start_year/month/day, days_per_round, max_rounds
    pub topology_bounds: TopologyBounds,   // max_llm_major_powers, max_theaters_per_power, max_staff_stages (D_max)
    pub files: PackFiles,                  // explicit relative paths to domain modules
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackFiles {
    pub map: String,        // .json or .toml
    pub weather: String,    // .json or .toml
    pub factions: String,   // .json or .toml
    pub unit_types: String, // .json or .toml
    pub oob: String,        // .json or .toml
    pub economy: String,    // .json or .toml
    pub tech: String,       // .json or .toml
    pub events: String,     // .json or .toml
    pub roles: String,      // .json or .toml
    #[serde(default)]
    pub assets: Option<String>, // optional .json or .toml AssetManifest
}
```

#### Canonical `LoadedScenario` & `ScenarioBundle`
```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedScenario {
    pub bundle: ScenarioBundle,
    pub bundle_hash: ScenarioBundleHash,     // [u8; 32]
    pub assets: Option<ValidatedAssets>,     // excluded from bundle_hash (RSK-086)
    pub warnings: Vec<ScenarioWarning>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedAssets {
    pub manifest: AssetManifest,
    pub png_blobs: BTreeMap<String, Vec<u8>>, // canonical forward-slash relpath -> verified PNG bytes
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScenarioBundle {
    pub meta: ScenarioMeta,
    pub map: MapBundle,          // dense row-major Vec<HexDef> (len == width * height)
    pub weather: WeatherSpec,
    pub factions: FactionsSpec,
    pub unit_types: UnitTypesSpec,
    pub oob: OobSpec,
    pub economy: EconomySpec,
    pub tech: TechSpec,
    pub events: EventsSpec,
    pub roles: RolesSpec,
}
```

#### Domain Schema Summary (Pure Integer / Fixed-Point Basis Points `0..=10_000`)

| Domain Module | Canonical Types & Key Fields | Static Validation Rules |
| :--- | :--- | :--- |
| **Material & Map (`MapBundle`, `HexDef`)** | `MaterialId(String)` (`^[a-z][a-z0-9_]{0,31}$`), `MaterialMap = BTreeMap<MaterialId, i64>`. Rectangular flat-top `odd-q` grid (`width: u16`, `height: u16`, `HexId(u32) = y * width + x`). Raw file supports `default_terrain`, `default_weather_zone`, and sparse `hex_overrides: Vec<HexOverride>` expanded into dense `Vec<HexDef>` carrying `terrain`, `weather_zone_id`, `sea_zone_id`, `initial_owner: Option<NationId>`, `city_name`, `victory_points`, `port_level`, `airfield_level`, `depot_level`, `fort_level`, `rail: bool`, `road: bool`, and 6-dir `HexDir { N, NE, SE, S, SW, NW }` edge flags (`river_edges`, `strait_edges`). | `width > 0 && height > 0 && width * height <= 65_536` checked prior to allocation; zero duplicate override coordinates; every `weather_zone_id` and `initial_owner` exists; `river_edges` and `strait_edges` are symmetric across opposite `odd-q` neighbors (or rejected on map edge); ocean hexes cannot host land cities/airfields/rails. |
| **Weather (`WeatherSpec`)** | `zones: BTreeMap<WeatherZoneId, WeatherZoneDef>` with `initial_weather: WeatherState` (`Clear`, `MudRain`, `SnowBlizzard`, `RoughSeasStorm`) and per-season transition weights in basis points (`BTreeMap<Season, [u16; 4]>`). | Every zone's per-season transition weights sum to exactly `10_000` bps (`CINV-1` exact fixed-point). |
| **3-Tier Factions (`FactionsSpec`)** | `sides: BTreeMap<SideId, SideDef>` (`Playable(PlayableSide::{Allies, Axis})` or `Neutral`), `major_powers: BTreeMap<MajorPowerId, MajorPowerDef>` (`side_id`, `initial_belligerent: bool`, `initial_morale_bps`, `initial_mobilization_bps`, `capital_hex`), `minor_nations: BTreeMap<MinorNationId, MinorNationDef>` (`side_id`, `controlling_major_power: Option<MajorPowerId>`, `initial_morale_bps`, `initial_mobilization_bps`, `capitulation_threshold_bps`, `capital_hex`, `spawnable_midgame: bool`). | Exactly two playable sides (`Allies`, `Axis`); every `MajorPower` references `Allies` or `Axis` (never neutral); unaligned neutral `MinorNation`s each occupy an isolated `Neutral` side with `controlling_major_power == None`; aligned `MinorNation`s match their `controlling_major_power`'s playable side; capital hexes exist on land. |
| **Unit Types (`UnitTypesSpec`)** | `ground: BTreeMap<UnitTypeId, GroundUnitTypeDef>`, `naval: BTreeMap<UnitTypeId, NavalShipTypeDef>`, `air: BTreeMap<UnitTypeId, AirWingTypeDef>` carrying integer combat/defense/movement/range/sensor/fuel stats, `ic_cost: i64`, `manpower_cost: i64`, `material_costs: MaterialMap`, `refit_material_costs: MaterialMap`, `tech_track: Option<TechTrackId>`. | Positive HP/strength caps, non-negative costs and `MaterialMap` entries, valid `tech_track` references, unique IDs within each domain. |
| **OOB & Command Trees (`OobSpec`)** | `command_nodes: BTreeMap<CommandNodeId, CommandNodeDef>` (`major_power_id`, `parent: Option<CommandNodeId>`, `kind: { NationalHighCommand, TheaterBranchCommand, FieldHq { hex: HexCoord } }`), `ground_units: BTreeMap<UnitId, GroundUnitPlacement>`, `port_ships: BTreeMap<ShipId, PortShipPlacement>`, `task_forces: BTreeMap<TaskForceId, TaskForcePlacement>` (holding `ships: BTreeMap<ShipId, NavalShipPlacement>`), `air_wings: BTreeMap<AirWingId, AirWingPlacement>`, `fixed_attachments: Vec<FixedAttachmentPlacement>`. | Only `MajorPower`s own command nodes (`MinorNation` command trees rejected); exactly one `NationalHighCommand` root per `MajorPower`; strictly acyclic parent pointers with matching `major_power_id`; every unit/ship/Task Force/air wing references a valid command node under its owner `MajorPower`; at most 1 primary ground unit per hex (`CINV-6`); every `ShipId` is globally unique across `port_ships` and `task_forces` (`CINV-6`); ports/airfields exist on placement hexes. |
| **Economy & Convoys (`EconomySpec`)** | `initial_stockpiles: BTreeMap<MajorPowerId, NationEconomyInit>` (`materials: MaterialMap`, `fuel: i64`, `manpower: i64`, `civilian_factories: u32`, `military_factories: u32`), `factory_rules` (IC per military factory, `input_recipe: MaterialMap`, civilian-to-military conversion IC cost, new military factory IC cost, mine build IC cost), `deposit_hexes: BTreeMap<HexId, DepositDef>` (`yield_per_turn: MaterialMap`, `fuel_yield: i64`, `starts_developed: bool`), `convoy_routes: BTreeMap<ConvoyRouteId, ConvoyRouteDef>` (`sender`, `receiver`, `origin_port`, `dest_port`, `sea_zone_path: Vec<SeaZoneId>`, `materials: MaterialMap`, `fuel: i64`). | Non-negative stockpiles, costs, and yields; deposit hexes exist on land; convoy endpoints are valid port hexes; `sea_zone_path` is non-empty and references defined sea zones. |
| **Hardware R&D (`TechSpec`)** | `tracks: BTreeMap<TechTrackId, TechTrackDef>` (`max_tier: u8`, `tier_costs_ic: Vec<i64>`, `tier_modifiers: Vec<TechTierModifiers>` in integer/bps), `national_affinities: BTreeMap<MajorPowerId, BTreeMap<TechTrackId, u16>>`. | `tier_costs_ic.len() == max_tier` and `tier_modifiers.len() == max_tier`; affinities `> 0` bps; valid `MajorPowerId` and `TechTrackId` references. |
| **Declarative Events (`EventsSpec`)** | `events: BTreeMap<EventId, DeclarativeEventDef>` (`one_shot: bool`, `condition: ConditionExpr`, `decision_prompt: Option<DecisionSpec>`, `effects: Vec<EventEffect>`). `ConditionExpr` supports `All(Vec)`, `Any(Vec)`, `Not(Box)`, plus leaf predicates (`TurnAtLeast`, `DateAtLeast`, `HexControlledBy`, `NationBelligerent`, `NationCapitulated`, `DecisionFlagSet`, `AlignmentAtLeast`). `EventEffect` supports `SetBelligerent`, `DeclareWar`, `AlignMinor`, `TransferHexes`, `SpawnMinorNation`, `AdjustMorale`, `AdjustMobilization`, `SetDecisionFlag`, `GrantResources`, `TriggerVictory`. | Condition AST nesting depth `<= 8` (`MAX_EVENT_CONDITION_DEPTH`); zero executable scripts; every referenced hex, nation, `MajorPower`, and `Side` exists; `SpawnMinorNation` references a `MinorNation` flagged `spawnable_midgame == true` and binds it to an explicit controlling `MajorPower` (`CINV-6`). |
| **LLM Staff Topology (`RolesSpec`)** | `staff_cycle: Vec<StaffStageDef>` (`stage_id`, `depends_on: Vec<StageId>`, `roles: Vec<RoleArchetype>`), `power_roles: BTreeMap<MajorPowerId, Vec<RoleBindingDef>>` (`role_id`, `archetype: RoleArchetype::{CivilianLeadership, IntelligenceOffice, HighCommand, TheaterBranchCommander}`, `command_node_id: CommandNodeId`). | `staff_cycle` is a non-empty DAG (acyclic `depends_on`) with stage count `<= topology_bounds.max_staff_stages`; active LLM `MajorPower` count `<= topology_bounds.max_llm_major_powers`; theater/branch roles per power `<= topology_bounds.max_theaters_per_power`; every `command_node_id` belongs to the same `MajorPowerId`; zero `MinorNation` bindings (`RSK-041`). |

#### Cross-Language `AssetManifest` DTO (`codegen`-gated via `schemars` + `ts-rs`)
```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[cfg_attr(feature = "codegen", ts(export))]
#[serde(deny_unknown_fields)]
pub struct AssetManifest {
    pub asset_manifest_version: AssetVersion, // major == 1 required (RSK-050, RSK-145)
    pub atlases: BTreeMap<String, AtlasDef>,
    #[serde(default)]
    pub terrain_overrides: BTreeMap<String, SpriteRef>,
    #[serde(default)]
    pub unit_overrides: BTreeMap<String, SpriteRef>,
    #[serde(default)]
    pub stamp_overrides: BTreeMap<String, SpriteRef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[cfg_attr(feature = "codegen", ts(export))]
#[serde(deny_unknown_fields)]
pub struct AssetVersion {
    pub major: u16,
    pub minor: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[cfg_attr(feature = "codegen", ts(export))]
#[serde(deny_unknown_fields)]
pub struct AtlasDef {
    pub path: String, // relative .png path inside pack
    pub width: u32,   // verified against PNG IHDR (1..=4096)
    pub height: u32,  // verified against PNG IHDR (1..=4096)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[cfg_attr(feature = "codegen", ts(export))]
#[serde(deny_unknown_fields)]
pub struct SpriteRef {
    pub atlas: String, // must exist in AssetManifest::atlases
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,        // x + w <= atlas.width && y + h <= atlas.height
}
```
*Compatible-major unknown-key behavior (`RSK-023`, `RSK-050`, `RSK-145`):* When `asset_manifest_version.major == 1`, override keys in `terrain_overrides`, `unit_overrides`, or `stamp_overrides` that do not match a known terrain/unit-type/stamp key in the scenario emit `ScenarioWarning::UnknownSpriteKey` and are retained or safely ignored so `map_renderer` falls back to procedural NATO art. When `asset_manifest_version.major != 1`, both CLI and library loader return `Err(ScenarioError::VersionMismatch { .. })`.

### 2.4 Canonical Hashing & Containment Algorithms

1. **Relative Path Normalization & Containment (`CINV-5`, `RSK-052`, `RSK-060`):**
   * `validate_rel_path(raw: &str) -> Result<String, ScenarioError>` rejects empty strings, leading `/`, any `\`, any `:` (rejecting Windows drive letters and schemes), any NUL byte, and any `.` or `..` segment. Only normalized forward-slash relative paths are stored.
   * When reading from `.openhex`/`.zip`, any entry with `entry.is_symlink()` is rejected immediately, duplicate normalized entry names are rejected, and entry count (`<= 1_024`), single-file bytes (`<= 16 MiB`), and cumulative decompressed bytes (`<= 64 MiB`, enforced during read via `Read::take`, never trusting zip header `uncompressed_size` alone) are checked prior to allocation.
   * When reading from a local directory (`load_from_dir`), OS path separators are normalized `\` → `/` before lookup, filesystem symlinks inside the pack directory are rejected via `symlink_metadata`, and the directory walk enforces the same entry/byte caps and stray-file rejection so directory and `.openhex` loads behave identically.
2. **Pure-Rust PNG Header Validation (`CINV-5`):**
   * Every atlas path must end with `.png` (case-insensitive check rejecting `.svg` or other extensions).
   * Validates minimum length (`>= 24` bytes), exact 8-byte PNG signature (`[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]`), `IHDR` length `== 13` (bytes `8..12`), chunk type `b"IHDR"` (bytes `12..16`), big-endian `width` (`16..20`) and `height` (`20..24`) both within `1..=4_096`, and matching `AtlasDef.width`/`AtlasDef.height` plus in-bounds `SpriteRef` rectangles (`checked_add`).
3. **Canonical `scenario_bundle_hash` (`CINV-1`, `RSK-060`, `RSK-086`):**
   * Constructs a private `HashableScenarioPayload<'a>` via exhaustive struct destructuring of `ScenarioBundle` (so adding a new gameplay field fails to compile until hashed; `LoadedScenario.assets` is outside `ScenarioBundle` and never enters the hash).
   * Initializes `Sha256::new()`, updates with domain separator `b"open-hex:scenario-bundle:v1\0"`, and streams compact JSON via `serde_json::to_writer(&mut sha_writer, &payload)` (where `sha_writer` wraps `Sha256::update` in a 6-line `std::io::Write` adapter for `sha2 0.11`). Zero raw floats and `BTreeMap`-only collections guarantee identical byte streams across Windows, Linux, and `wasm32`.

### 2.5 System Invariants

| Invariant ID | Traceability | Specification |
| :--- | :--- | :--- |
| **INV-1** | `CINV-1`, `RSK-060`, `RSK-086` | Equivalent scenario packs (unpacked directory vs. `.openhex` archive, JSON vs. TOML domain files, differing visual `AssetManifest` PNG overrides) must parse into bit-identical `ScenarioBundle` gameplay structures and identical SHA-256 `scenario_bundle_hash` digests across Windows `x86_64`, Linux `x86_64`, and `wasm32-unknown-unknown`, with zero raw floats (`f32`/`f64`), zero `usize`/`isize`, and exclusively `Vec`/`BTreeMap`/`BTreeSet` deterministic ordering. |
| **INV-2** | `CINV-3` | No `scenario_schema` manifest or `ScenarioBundle` struct may accept or serialize LLM `baseUrl`, API keys, bearer tokens, or provider credentials; `#[serde(deny_unknown_fields)]` across all manifest/domain structs deterministically rejects any embedded credential or endpoint fields. |
| **INV-3** | `CINV-5`, `RSK-050`, `RSK-052`, `RSK-145` | Ingestion performs strictly declarative JSON/TOML deserialization (zero YAML, zero executable code), enforces forward-slash relative path containment (rejecting `..`, leading `/`, `\`, `:`, and symlinks), enforces pre-allocation caps (`<= 1,024` entries, `<= 64 MiB` total decompressed, `<= 16 MiB` per file, `<= 65,536` hexes), validates PNG-only overrides (8-byte signature + `IHDR` `1..=4096` × `1..=4096`, zero `.svg`), and uniformly rejects `asset_manifest_version.major != 1`. |
| **INV-4** | `CINV-6`, `RSK-041`, `RSK-051` | Every accepted `ScenarioBundle` satisfies static structural integrity: exactly two playable sides (`Allies`, `Axis`) plus isolated neutral `MinorNation` sides; single-owner acyclic command trees strictly on `MajorPower`s (zero `MinorNation` command trees); acyclic bounded LLM staff-cycle topologies; valid canonical `MaterialId` slugs; symmetric flat-top `odd-q` hex edges; at most one primary starting ground unit per hex; and globally disjoint ship IDs across port rosters and active Task Forces. |
| **INV-5** | `RSK-039`, `RSK-079`, `RSK-123`, `RSK-124`, `RSK-127` | `crates/scenario_schema` (`default = []`) compiles cleanly to `wasm32-unknown-unknown` with zero C `-sys` crates, zero `codegen` (`schemars`/`ts-rs`) crate unification, zero native `cli` dependencies, and passes `#![deny(clippy::panic, clippy::unwrap_used, clippy::expect_used)]` on all production library paths. |
| **INV-6** | `RSK-077`, `RSK-086`, `RSK-126`, `RSK-136` | Exact-match equality is enforced on `schema_version`, `ruleset_version`, and `canonical_hash_version` (zero minor-bump elision); `crates/xtask` generated `packages/protocol-types` (`AssetManifest` JSON Schema + ESM `.ts` bindings with `.js` import extensions) and Rust/TS `PROTOCOL_ABI_VERSION` remain byte-identical to `cargo run -p xtask -- check`. |

### 2.6 External Versions

| Dependency / Tool | Pinned Version / Spec | Purpose & Feature Flags | Official Source URL |
| :--- | :--- | :--- | :--- |
| **Rust Toolchain** | `1.100.1` (Edition `2024`, `wasm32-unknown-unknown`) | Pinned in `rust-toolchain.toml` for deterministic native + WASM compilation (`CINV-1`) | https://releases.rs/docs/1.100.1/ |
| **`serde`** | `1.0.229` (`features = ["derive"]`) | Declarative deserialization with `#[serde(deny_unknown_fields)]` | https://crates.io/crates/serde |
| **`serde_json`** | `1.0.154` | `.json` parsing and streaming compact canonical hashing | https://crates.io/crates/serde_json |
| **`toml`** | `1.2.3+spec-1.1.0` | `.toml` manifest and domain file parsing | https://crates.io/crates/toml |
| **`zip`** | `9.8.2` (`default-features = false, features = ["deflate-flate2"]`) | Pure-Rust `.openhex`/`.zip` reading (and writing in `cli` feature) | https://crates.io/crates/zip |
| **`flate2`** | `1.1.11` (`default-features = false, features = ["rust_backend"]`) | Pure-Rust `miniz_oxide` DEFLATE backend for `zip` (zero C `-sys` crates) | https://crates.io/crates/flate2 |
| **`sha2`** | `0.11.1` | Canonical SHA-256 `scenario_bundle_hash` and `PROTOCOL_ABI_VERSION` | https://crates.io/crates/sha2 |
| **`thiserror`** | `2.0.21` | Typed fallible `ScenarioError` definitions | https://crates.io/crates/thiserror |
| **`clap`** | `4.6.10` (`features = ["derive"]`, native `cli` optional dep only) | `open-hex-scenario` CLI argument parser (`validate`, `pack`) | https://crates.io/crates/clap |
| **`schemars`** | `1.2.3` (opt-in `codegen` feature only) | JSON Schema Draft 2020-12 export for `AssetManifest` in `xtask` | https://crates.io/crates/schemars |
| **`ts-rs`** | `12.0.1` (opt-in `codegen` feature only; `TS_RS_IMPORT_EXTENSION = ".js"`) | TypeScript ESM DTO export for `AssetManifest` in `xtask` | https://crates.io/crates/ts-rs |
| **`wasm-bindgen` / `wasm-bindgen-cli`** | `0.2.130` (dev-dep + CLI lock) | `wasm32-unknown-unknown` test harness bridge | https://crates.io/crates/wasm-bindgen |
| **`wasm-bindgen-test`** | `0.3.80` (dev-dep, paired with `wasm-bindgen 0.2.130`) | Node 22 LTS `wasm32` hash-parity verification (`RSK-070`, `RSK-078`) | https://crates.io/crates/wasm-bindgen-test |

---

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In-Scope vs. Out-of-Scope Boundaries
* **In Scope:**
  * Root Cargo workspace bootstrap (`Cargo.toml` with `resolver = "2"`, `rust-toolchain.toml`, `.cargo/config.toml`) and minimal `crates/xtask` (`codegen`/`check`) + `packages/protocol-types` exporting `AssetManifest` and `PROTOCOL_ABI_VERSION`.
  * Pure-Rust `crates/scenario_schema` library (`load_from_zip_bytes`, native `load_from_dir`, static graph/asset validator, canonical SHA-256 `compute_bundle_hash`) and native `cli`-gated `open-hex-scenario` (`validate`, reproducible `pack`).
  * Self-contained synthetic test fixtures verifying every domain module, edge case, and native-vs-`wasm32` hash parity.
* **Out of Scope (Handled by Later Cuts or Post-v1):**
  * Runtime `WorldState` instantiation, turn simulation, Fog of War, or PRNG execution (`sim_core`..`turn_engine`).
  * Actual European/Atlantic Theater campaign data files (`europe_atlantic_scenario` Cut 17).
  * WebAssembly JS FFI bindings / `wasm-pack` dual builds (`wasm_bridge` Cut 14).
  * GPU texture decoding, `gl.MAX_TEXTURE_SIZE` clamping, or VRAM budget enforcement (`map_renderer` Cut 15).
  * SC:WaW binary map/script importers, YAML manifests, `.svg` mod art overrides, GUI map/scenario editors, and automated schema-migration scripts.

### 3.2 Deferred Options & v1 Scope Simplifications

| Option / Item | Status | Rationale & Architectural Alignment Note |
| :--- | :--- | :--- |
| **SPDX expression validation & `CC-BY-4.0` `attribution`/`NOTICE` enforcement (`RSK-060`)** | **Simplified for v1 (Dropped validation; kept optional plain string metadata)** | License validation in an open-source loader is not an enforcement boundary (anyone can remove it or spoof strings). Keeping `license: Option<String>` and `attribution: Option<String>` as plain metadata drops the `spdx` dependency and conditional `NOTICE` file logic while keeping `RSK-060`'s OS path normalization and reproducible `.openhex` pack target. *Brief sync note:* supersedes `RSK-060`'s SPDX/`CC-BY-4.0` validation bullet in `docs/openspec/architecture_brief.md` Section 5. |
| **Zip compression-ratio cap (`<= 50x`), dedicated PNG count cap, and PNG CRC-32 chunk walker (`RSK-052`)** | **Simplified for v1 (Dropped)** | Under trusted-mods v1 scope, a `<= 50x` ratio cap risks false-positive rejections on valid repetitive hex-map JSON files, PNG count is redundant once entry count (`<= 1,024`) and total decompressed bytes (`<= 64 MiB`) are capped, and `map_renderer` handles corrupted PNG pixel data via browser decode fallback. Kept total decompressed cap, per-file cap, entry count cap, `width * height <= 65,536` cap, strict relative-path rule, zip symlink rejection, and PNG 8-byte signature + `IHDR` `<= 4096x4096`. |
| **Two-mode `asset_manifest_version` major-mismatch fallback (`RSK-050`, `RSK-145`)** | **Simplified for v1 (Uniform hard rejection)** | v1 only defines asset major version `1`. Uniformly rejecting `major != 1` in both CLI and loader eliminates mode branching and aligns with `RSK-077`'s exact-match policy across all other v1 version headers, while preserving unknown-sprite-key warnings/fallback on `major == 1` (`RSK-023`). |
| **Full PNG `IDAT` pixel decompression via `png` crate** | **Deferred post-v1** | Avoids adding a pixel decoder to `.wasm` and prevents allocating up to 64 MiB transient RGBA buffers per `4096x4096` atlas inside 32-bit WASM linear memory; `map_renderer` decodes PNGs in the browser and falls back to procedural NATO art on decode error. |
| **Multi-file splitting per single domain (e.g. `events = ["a.toml", "b.toml"]`)** | **Deferred post-v1** | One file path per domain module in `PackFiles` keeps manifest resolution and error attribution simple for v1 while still letting authors pick JSON or TOML per domain. |
| **Automated schema-migration tooling & minor-bump default elision (`RSK-015`, `RSK-077`)** | **Deferred post-v1** | v1 locks exact version equality (`schema_version`, `ruleset_version`, `canonical_hash_version`) with `#[serde(deny_unknown_fields)]`. |

---

## 4. Implementation Plan & Verification Strategy

### 4.1 Target Files Delta Table

| Target File | Action | Scope / Architectural Delta |
| :--- | :--- | :--- |
| `Cargo.toml` | `NEW` | Root virtual Cargo workspace with `resolver = "2"`, `members = ["crates/scenario_schema", "crates/xtask"]`, `default-members = ["crates/scenario_schema"]` (excluding `xtask` per `RSK-079`/`RSK-124`), shared `[workspace.package]` (`edition = "2024"`, `license = "MIT OR Apache-2.0"`), and pinned `[workspace.dependencies]`. |
| `rust-toolchain.toml` | `NEW` | Pins Rust `1.100.1`, `targets = ["wasm32-unknown-unknown"]`, and `components = ["clippy", "rustfmt"]` (`CINV-1`, `RSK-039`). |
| `.cargo/config.toml` | `NEW` | Configures `[target.wasm32-unknown-unknown] runner = "wasm-bindgen-test-runner"` (`RSK-078`) and `[env] TS_RS_IMPORT_EXTENSION = ".js"` (`RSK-136`). |
| `crates/scenario_schema/Cargo.toml` | `NEW` | Library crate (`default = []`) with pure-Rust `zip 9.8.2` (`deflate-flate2`) + `flate2 1.1.11` (`rust_backend`), opt-in `codegen` feature (`schemars`, `ts-rs`), opt-in `cli` feature gating `[[bin]] name = "open-hex-scenario"` (`required-features = ["cli"]`) with native-only optional `clap`, and `wasm32` `wasm-bindgen-test` dev-deps (`RSK-127`). |
| `crates/scenario_schema/src/lib.rs` | `NEW` | Crate-level `#![deny(clippy::panic, clippy::unwrap_used, clippy::expect_used)]` (non-test), version/cap constants, and public API exports (`load_from_zip_bytes`, native `load_from_dir`, `compute_bundle_hash`, `PROTOCOL_ABI_VERSION`, `cli`-gated `pack_dir_to_openhex`). |
| `crates/scenario_schema/src/protocol_abi.rs` | `NEW` | Generated Rust constant `PROTOCOL_ABI_VERSION` emitted by `crates/xtask` (`RSK-126`). |
| `crates/scenario_schema/src/error.rs` | `NEW` | `ScenarioError`, `ErrorCode`, and `ScenarioWarning` types with deterministic machine-readable codes, file path, field path, and JSON serialization. |
| `crates/scenario_schema/src/types/mod.rs` | `NEW` | Root manifest & bundle types (`ScenarioManifest`, `PackFiles`, `CalendarSpec`, `TopologyBounds`, `MaterialId`, `MaterialMap`, `HexCoord`, `HexId`, `HexDir`, `ScenarioMeta`, `ScenarioBundle`, `ScenarioBundleHash`, `LoadedScenario`, `ValidatedAssets`). |
| `crates/scenario_schema/src/types/map.rs` | `NEW` | Sparse input map schema, canonical dense `MapBundle` / `HexDef`, flat-top `odd-q` neighbor lookup, and `WeatherSpec` basis-point transition tables. |
| `crates/scenario_schema/src/types/factions.rs` | `NEW` | 3-tier `FactionsSpec` (`SideDef`, `PlayableSide`, `MajorPowerDef`, `MinorNationDef`) and `RolesSpec` (`StaffStageDef`, `RoleBindingDef`, `RoleArchetype`). |
| `crates/scenario_schema/src/types/oob.rs` | `NEW` | `UnitTypesSpec` (ground/naval/air templates) and `OobSpec` (`CommandNodeDef`, `GroundUnitPlacement`, `PortShipPlacement`, `TaskForcePlacement`, `AirWingPlacement`, `FixedAttachmentPlacement`). |
| `crates/scenario_schema/src/types/economy_events.rs` | `NEW` | `EconomySpec` (stockpiles, factories, deposit hexes, convoy routes), `TechSpec` (tracks, tiers, affinities), and `EventsSpec` (`ConditionExpr`, `EventEffect`, `DecisionSpec`). |
| `crates/scenario_schema/src/types/assets.rs` | `NEW` | `AssetManifest`, `AssetVersion`, `AtlasDef`, `SpriteRef` with opt-in `#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]`. |
| `crates/scenario_schema/src/source.rs` | `NEW` | `PackSource`, strict forward-slash `validate_rel_path`, pure-Rust `zip` extraction with `Read::take` byte/entry/symlink limits, and native `load_dir_source` (`\` → `/` normalization and symlink rejection). |
| `crates/scenario_schema/src/loader.rs` | `NEW` | `load_from_zip_bytes` and native `load_from_dir` orchestrating `scenario.toml` XOR `scenario.json`, exact version gates, `.json`/`.toml` dispatch, stray-file rejection, and sparse-to-dense `MapBundle` expansion. |
| `crates/scenario_schema/src/validate.rs` | `NEW` | Static validator covering `odd-q` edge symmetry, 3-tier factions, acyclic command trees & staff-cycle DAGs, topology bounds, `MaterialId` slugs, single-unit-per-hex & ship conservation, event AST depth/refs, `asset_manifest_version` major `== 1`, unknown-key warnings, and pure-Rust PNG signature + `IHDR` `<= 4096x4096` checks. |
| `crates/scenario_schema/src/hash.rs` | `NEW` | Exhaustive gameplay-only `HashableScenarioPayload<'a>`, `Sha256Writer`, and domain-separated streaming compact JSON `compute_bundle_hash` (`CINV-1`, `RSK-086`). |
| `crates/scenario_schema/src/pack.rs` | `NEW` | `#[cfg(feature = "cli")]` reproducible `.openhex` archive builder (pre-validates directory, sorted entries, fixed `1980-01-01 00:00:00` timestamp, `0644` permissions, Deflate level `6`, atomic temp-file + rename; `RSK-060`). |
| `crates/scenario_schema/src/bin/open_hex_scenario.rs` | `NEW` | `cli`-feature-gated binary implementing `validate` and `pack` subcommands with `--format text|json` and deterministic exit codes `0`/`2`/`3` (`RSK-127`, `RSK-131`). |
| `crates/xtask/Cargo.toml` | `NEW` | Standalone workspace build-helper enabling `scenario_schema/codegen` (`schemars`, `ts-rs`, `serde_json`, `sha2`), excluded from workspace `default-members` (`RSK-079`, `RSK-124`). |
| `crates/xtask/src/main.rs` | `NEW` | Implements `codegen` and `check` subcommands emitting `AssetManifest` JSON Schema + ESM `.ts` bindings + deterministic `PROTOCOL_ABI_VERSION` in both Rust and TypeScript (`RSK-126`, `RSK-136`). |
| `packages/protocol-types/package.json` | `NEW` | Committed zero-WASM ESM workspace package declaring `"exports"` for generated TypeScript DTOs and `.json` schemas (`RSK-079`, `RSK-136`). |
| `packages/protocol-types/generated/*` | `NEW` | Generated `schemas/AssetManifest.schema.json`, `ts/AssetManifest.ts`, `ts/AssetVersion.ts`, `ts/AtlasDef.ts`, `ts/SpriteRef.ts`, `ts/protocol_abi.ts`, and `ts/index.ts`. |
| `crates/scenario_schema/tests/common/mod.rs` | `NEW` | Self-contained programmatic valid/mutated scenario fixture builder (emitting directories, `.openhex` zip bytes, JSON/TOML variants, and valid/invalid PNG headers). |
| `crates/scenario_schema/tests/hash_and_determinism.rs` | `NEW` | Native test suite verifying `INV-1`, `INV-6`, `G-1` (dir vs. `.openhex`, JSON vs. TOML, differing PNG `AssetManifest` overrides, path normalization, exact version equality). |
| `crates/scenario_schema/tests/validation_and_containment.rs` | `NEW` | Native test suite verifying `INV-2`, `INV-3`, `INV-4`, `G-2`, `G-3` (YAML, unknown fields, `baseUrl`/credential keys, version mismatches, path escapes, symlinks, stray files, byte/entry/hex caps, `.svg`/bad/oversized PNGs, cyclic graphs, Minor Nation trees, hex/ship conservation, event AST depth). |
| `crates/scenario_schema/tests/cli_integration.rs` | `NEW` | `#[cfg(feature = "cli")]` test suite verifying `CUJ-1`–`CUJ-4`, `G-5` (`validate` text/json, exit codes `0`/`2`/`3`, reproducible byte-identical `pack` output). |
| `crates/scenario_schema/tests/wasm_parity.rs` | `NEW` | `#[cfg(target_arch = "wasm32")]` `wasm-bindgen-test` suite verifying `INV-1`, `INV-5`, `G-1`, `G-4` (identical canonical `scenario_bundle_hash` vs. native golden digest and panic-free negative rejections on Node 22 LTS). |

### 4.2 Invariant & Requirement Coverage Table

| Requirement / Invariant | Primary Verification Tier | Target Verification File | Grading / Verification Policy |
| :--- | :--- | :--- | :--- |
| **INV-1 / G-1** (`CINV-1`: cross-platform canonical hash determinism, dir/zip & JSON/TOML parity, asset-override exclusion) | `unit` | `crates/scenario_schema/tests/hash_and_determinism.rs`, `crates/scenario_schema/tests/wasm_parity.rs` | Deterministic Assertion |
| **INV-2 / G-2** (`CINV-3`: zero `baseUrl`/credential fields via `#[serde(deny_unknown_fields)]`) | `unit` | `crates/scenario_schema/tests/validation_and_containment.rs` | Deterministic Assertion |
| **INV-3 / G-2** (`CINV-5`: JSON/TOML-only, path containment, symlinks, stray files, byte/entry/hex caps, PNG signature/`IHDR <= 4096`, `asset_manifest_version` major `!= 1`) | `unit` | `crates/scenario_schema/tests/validation_and_containment.rs`, `crates/scenario_schema/tests/wasm_parity.rs` | Deterministic Assertion |
| **INV-4 / G-3** (`CINV-6`: 3-tier factions, acyclic command/staff DAGs, topology bounds, `MaterialId`, `odd-q` edge symmetry, 1-unit-per-hex & ship conservation) | `unit` | `crates/scenario_schema/tests/validation_and_containment.rs` | Deterministic Assertion |
| **INV-5 / G-4** (`wasm32` compilation, zero C `-sys` / `codegen` / `cli` deps, panic-free lints) | `linter`, `probe` | `crates/scenario_schema/Cargo.toml`, `crates/scenario_schema/src/lib.rs`, `crates/scenario_schema/tests/wasm_parity.rs` | Deterministic Assertion |
| **INV-6 / G-6** (Exact version equality, `xtask` codegen & drift gate, `.js` ESM imports, `PROTOCOL_ABI_VERSION` lockstep) | `unit`, `probe` | `crates/scenario_schema/tests/hash_and_determinism.rs`, `crates/xtask/src/main.rs` | Deterministic Assertion |
| **G-5** (CLI `validate` text/json diagnostics, exit codes `0`/`2`/`3`, reproducible `.openhex` `pack`) | `unit` | `crates/scenario_schema/tests/cli_integration.rs` | Deterministic Assertion |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Hermetic Offline Verification Plan
All checks execute offline against pinned `Cargo.lock` and `rust-toolchain.toml` (`1.100.1`) with zero network calls or external services:

1. **Native Workspace Build & Unit/Integration Tests (`RSK-124`, `RSK-127`):**
   * `cargo test` (runs over `[workspace] default-members`, excluding `crates/xtask`)
   * `cargo test -p scenario_schema --features cli` (explicitly tests CLI `validate`/`pack` and exit codes)
2. **`wasm32` Target Compilation & Dependency Isolation Probes (`RSK-039`, `RSK-079`, `RSK-127`):**
   * `cargo check --target wasm32-unknown-unknown -p scenario_schema`
   * `cargo tree -p scenario_schema --target wasm32-unknown-unknown` — verify zero occurrences of `schemars`, `ts-rs`, `clap`, or any C `*-sys` crate.
3. **`wasm32` Determinism & Panic-Free Verification (`CINV-1`, `RSK-070`, `RSK-078`):**
   * `cargo test --target wasm32-unknown-unknown -p scenario_schema` (executed via `.cargo/config.toml` `wasm-bindgen-test-runner` on Node 22 LTS using `wasm-bindgen-cli 0.2.130` matching `Cargo.lock`), asserting bit-identical `scenario_bundle_hash` parity against native Rust golden vectors and panic-free `Err` returns on malformed/oversized inputs.
4. **Static Linters & Formatting (`RSK-123`):**
   * `cargo fmt --all -- --check`
   * `cargo clippy --all-targets -- -D warnings`
   * `cargo clippy -p scenario_schema --features cli --all-targets -- -D warnings` (enforcing `#![deny(clippy::panic, clippy::unwrap_used, clippy::expect_used)]` on all non-test library code)
5. **Codegen Drift Gate (`RSK-126`, `RSK-136`):**
   * `cargo run -p xtask -- check` (asserts zero drift across `crates/scenario_schema/src/protocol_abi.rs` and `packages/protocol-types/generated/`, verifying `.js` relative ESM import extensions and matching `PROTOCOL_ABI_VERSION`).

#### 4.3.2 Behavioral Evaluation Harness Architecture
`Eval Scope: None (Purely Deterministic Cut — Verified 100% via Hermetic Unit Tests and Static Linters)`
