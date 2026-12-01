---
sdd_cut_archetype: module
sdd_spec_id: SPEC-scenario_schema
sdd_level: COMPONENT
sdd_implements: scenario_schema
---

# Design Specification: `scenario_schema`

## 1. Overview, Problem Statement & Operational Flows

### 1.1 Overview
`scenario_schema` (`crates/scenario_schema`) is the authoritative scenario-pack format, safe data-only loader, and validator for every playable campaign and community mod in `open-hex`—from built-in scenarios such as the European/Atlantic Theater to user-authored `.openhex` archives. *(Traceability note: `CINV-*` Cross-Cut Invariants and `RSK-*` Risk/Decision IDs throughout this document reference `docs/openspec/architecture_brief.md`.)*

In the finished product, `scenario_schema` serves as the single entry point between declarative campaign data on disk or in the browser and the simulation/rendering stack:
* **Modders & content authors** author declarative JSON/TOML campaign packs (hex maps, seasonal weather zones, 3-tier `Side -> MajorPower -> MinorNation` hierarchies, command trees, LLM staff-cycle topologies, unit definitions, starting Orders of Battle (OOBs), Industrial Capacity (IC)/convoy/R&D tables, declarative diplomatic events, and optional PNG sprite-atlas overrides) and verify or package them into reproducible `.openhex` archives using the `open-hex-scenario` CLI (§2.2).
* **The simulation engine (`sim_core`, `turn_engine`, `standard_ai`) and WebAssembly runtime (`wasm_bridge`)** ingest unpacked directories (native/CLI) or `.openhex` byte buffers (browser/Node) exclusively through `scenario_schema`, receiving a statically validated `ScenarioBundle` ready for `WorldState` initialization and a deterministic SHA-256 `scenario_bundle_hash` used by `match_protocol` to guarantee scenario parity across play-by-email (PBEM) exchanges and action-only replays.
* **The browser renderer (`map_renderer`)** receives validated `AssetManifest` descriptors (exported as JSON Schemas and TypeScript DTOs via `packages/protocol-types`) alongside verified PNG atlas blobs, falling back to procedural NATO counters whenever no overrides are supplied.

Because `scenario_schema` is the leaf dependency (`Depends on: None`) of the monorepo, this component also establishes the root Cargo and pnpm/TypeScript workspace bootstrap and the initial Rust-to-TypeScript schema and DTO codegen pipeline (`crates/xtask` exporting JSON Schemas and ESM TypeScript DTOs into `packages/protocol-types`; Step 2 of the workspace build pipeline in §2.2) without mutating leaf crate `crates/scenario_schema`.

### 1.2 Problem Statement
Downstream simulation, WebAssembly, rendering, and AI orchestration cuts require a single authoritative scenario ingestion boundary that eliminates four failure classes before `WorldState` instantiation (detailed normatively in §2.5 `INV-1`–`INV-6`):

1. **Cross-Platform Hash & Loader Drift (`CINV-1`, `RSK-060`, `RSK-086`):** PBEM turn bundles and action-only replays verify scenario parity solely via `scenario_bundle_hash`. Hashing raw archives or unnormalized filesystem inputs breaks determinism across OSes, source formats (directory vs. `.openhex`, JSON vs. TOML), and local cosmetic art overrides.
2. **Unsafe or Unbounded Mod Ingestion (`CINV-3`, `CINV-5`, `RSK-052`, `RSK-123`):** Loading inside a 32-bit `wasm32-unknown-unknown` linear memory (`panic = "abort"`) must fail deterministically via typed `Result` errors on forbidden formats, embedded credentials, escaping paths, oversized inputs, and malformed sprite assets without unbounded allocations or panics.
3. **Malformed Domain Topology Before Simulation (`CINV-6`, `RSK-041`, `RSK-051`):** Invalid coordinates, asymmetric edges, cyclic command or staff-cycle topologies, Minor Nation command trees, hex collisions, and dangling OOB/economy/event references would corrupt `sim_core` invariants or crash planners if not caught statically at load time.
4. **Build Target & Cross-Language DTO Contamination (`RSK-039`, `RSK-079`, `RSK-124`, `RSK-126`, `RSK-127`, `RSK-136`):** Without strict Cargo feature isolation and pure-Rust decoding, `wasm32` builds pull native/codegen/C-linked crates and TypeScript bindings drift from Rust DTOs.

### 1.3 Measurable Goals

| Goal ID | Objective | Measurable Acceptance Criterion |
| :--- | :--- | :--- |
| **G-1** | **Cross-Platform Canonical Determinism (`CINV-1`, `RSK-060`, `RSK-086`)** | Equivalent packs produce bit-identical `ScenarioBundle` structures and SHA-256 `scenario_bundle_hash` values across Windows `x86_64`, Linux `x86_64`, and `wasm32-unknown-unknown` (Node 22 LTS), satisfying §2.5 `INV-1`. |
| **G-2** | **Strict Declarative Validation & Containment (`CINV-3`, `CINV-5`, `RSK-050`, `RSK-052`, `RSK-077`, `RSK-145`)** | 100% of format, credential, source-reflection, containment, cap, and asset-header violations return typed `ScenarioError`s with zero code execution and zero panics (§2.5 `INV-2`, `INV-3`). |
| **G-3** | **Static Structural & Referential Graph Integrity (`CINV-6`, `RSK-041`, `RSK-051`)** | 100% of static domain, graph, topology-ceiling, and event-integrity violations are rejected with field-level diagnostics prior to `WorldState` construction (§2.5 `INV-4`). |
| **G-4** | **Pure-Rust Panic-Free `wasm32` Build & Feature Isolation (`RSK-039`, `RSK-079`, `RSK-123`, `RSK-124`, `RSK-127`)** | `crates/scenario_schema` (`default = []`) builds cleanly on `wasm32-unknown-unknown` with zero native/codegen/C `-sys` crates and passes non-test panic-free Clippy lints (§2.5 `INV-5`). |
| **G-5** | **CLI Validator & Reproducible `.openhex` Packager (`RSK-060`, `RSK-127`, `RSK-131`)** | `open-hex-scenario` (§2.2) validates directories and archives with deterministic exit codes/diagnostics and writes byte-identical `.openhex` archives across host OSes. |
| **G-6** | **Workspace & Rust-to-TS Codegen Bootstrap (`RSK-078`, `RSK-079`, `RSK-124`, `RSK-126`, `RSK-136`)** | `crates/xtask` (§2.2) and `packages/protocol-types` emit and compile ESM DTOs + `PROTOCOL_ABI_VERSION` without mutating `crates/scenario_schema`, passing drift checks and Node 22 ESM smoke verification (§2.5 `INV-6`). |

### 1.4 Critical User Journey (CUJ) Operational Matrix

| CUJ ID / Flow | CLI Invocation | Disk State Transition | Exit / Error Behavior |
| :--- | :--- | :--- | :--- |
| **CUJ-1: Validate Unpacked Scenario Directory** | `cargo run -p scenario_schema --features cli -- validate <dir> [--format text\|json]` | Read-only directory scan (§2.2, §2.4). Zero files written. | Exits `0` (valid with `scenario_id`, versions, `scenario_bundle_hash`, non-fatal warnings), `2` (validation error), or `3` (I/O or CLI usage error). |
| **CUJ-2: Validate Packed `.openhex` Archive** | `cargo run -p scenario_schema --features cli -- validate <pack.openhex> [--format text\|json]` | Read-only in-memory `.openhex` ingestion enforcing containment caps (§2.4). Zero temp files written. | Exits `0` with identical `scenario_bundle_hash` to CUJ-1 on equivalent packs, `2` on validation/containment error, or `3` on I/O or usage error. |
| **CUJ-3: Reject Policy-Violating or Version-Mismatched Pack** | `cargo run -p scenario_schema --features cli -- validate <bad_pack> --format json` | Read-only fail-fast rejection during containment, version, parsing, or static graph checks. | Exits `2`; emits deterministic JSON `ScenarioError` (`error_code`, file path, numeric `(line, column)`, structural `field_path`, fixed template message) strictly omitting raw parser text, source excerpts, or untrusted input values (§2.5 `INV-2`). |
| **CUJ-4: Build Reproducible `.openhex` Archive** | `cargo run -p scenario_schema --features cli -- pack <dir> --out <pack.openhex> [--format text\|json]` | Validates `<dir>` and rejects `--out` inside `<dir>`; on success, atomically writes a reproducible `.openhex` archive (§2.2). Output untouched on failure. | Exits `0` (prints `PackSummary` + `scenario_bundle_hash`), `2` on validation failure, or `3` on nested `--out`, I/O, or usage error. |
| **CUJ-5: Generate & Drift-Check `packages/protocol-types`** | `cargo run -p xtask -- codegen` and `cargo run -p xtask -- check` | `codegen` updates `packages/protocol-types/generated/` without modifying `crates/scenario_schema`; `check` compares generated outputs read-only (§2.2). | `codegen` exits `0` (non-zero on write error). `check` exits `0` on zero drift or `1` listing drifted paths. |
| **CUJ-6: Programmatic Library Load (Native & `wasm32`)** | `cargo test`, `cargo test -p scenario_schema --features cli`, and `cargo test --target wasm32-unknown-unknown -p scenario_schema --test wasm_parity` | Read-only in memory via `load_from_zip_bytes` (all targets) and `load_from_dir` (native only) (§2.2). | Returns `Ok(LoadedScenario)` or `Err(ScenarioError)` with zero panics; native and `wasm32` suites assert identical `bundle_hash`. |

---

## 2. Architecture, Interface Schemas & System Invariants

### 2.1 High-Level Architecture & Ingestion Pipeline

`crates/scenario_schema` exposes a target-agnostic pure-Rust ingestion pipeline shared identically by native directory loads (`cfg(not(target_arch = "wasm32"))`), native `.openhex` archive loads, and WebAssembly `Uint8Array` `.openhex` loads (`wasm_bridge`, `RSK-128`).

```mermaid
flowchart LR
    Dir["Unpacked Directory<br/>(native cfg only)"] --> Source["PackSource<br/>(Normalized RelPath -> Bytes,<br/>caps & symlink check)"]
    Zip[".openhex / .zip Bytes<br/>(native + wasm32,<br/>zip + flate2 rust_backend)"] --> Source
    Source --> Manifest["1. Manifest & Version Gate<br/>(scenario.toml XOR scenario.json,<br/>exact schema/ruleset/hash versions,<br/>stray-file rejection)"]
    Manifest --> Parse["2. Domain Deserialization<br/>(.json / .toml only,<br/>deny_unknown_fields,<br/>sparse MapBundle normalization)"]
    Parse --> Validate["3. Static Graph & Asset Validation<br/>(odd-q edges, 3-tier factions,<br/>acyclic trees/roles, MaterialId,<br/>OOB conservation, PNG IHDR)"]
    Validate --> Hash["4. Canonical Hasher<br/>(streaming compact JSON directly<br/>over &ScenarioBundle -> SHA-256)"]
    Hash --> Out["LoadedScenario<br/>(ScenarioBundle, ScenarioBundleHash,<br/>PackMetadata, Option&lt;ValidatedAssets&gt;, warnings)"]
    Out --> Sim["sim_core / turn_engine / wasm_bridge"]
    Out --> Render["AssetManifest + PNG blobs -> map_renderer"]
```

**Workspace & Feature Topology (`RSK-039`, `RSK-079`, `RSK-124`, `RSK-127`, `RSK-136`):**
* Root `Cargo.toml` sets `[workspace] resolver = "2"` and `default-members = ["crates/scenario_schema"]`, keeping `crates/xtask` and its `codegen` crates out of default and `wasm32` builds (§2.6).
* `crates/scenario_schema/Cargo.toml` sets `default = []` (`wasm32`-clean core library with zero C `-sys` crates, zero `schemars`/`ts-rs`, and zero `clap`), opt-in `codegen` (used solely by `crates/xtask`), and opt-in `cli = ["dep:clap"]` gating `[[bin]] name = "open-hex-scenario"` (`autobins = false`, explicit `path`, `required-features = ["cli"]`) plus a native-only `compile_error!` guard on `wasm32` (§2.6).
* `crates/scenario_schema/src/lib.rs` and `crates/scenario_schema/src/bin/open_hex_scenario.rs` enforce `#![cfg_attr(not(test), deny(clippy::panic, clippy::unwrap_used, clippy::expect_used))]` (`RSK-123`).

### 2.2 Public Library, CLI & Codegen Interfaces

#### Rust Library API (`crates/scenario_schema`)
```rust
pub const SCHEMA_VERSION: &str = "1.0";
pub const RULESET_VERSION: &str = "1.0";
pub const CANONICAL_HASH_VERSION: &str = "1.0";
pub const SUPPORTED_ASSET_MANIFEST_MAJOR: u16 = 1;
/// Reserved v1 default material slug (never auto-populated into empty MaterialMaps).
pub const DEFAULT_MATERIAL_ID: &str = "raw_materials";

/// Pre-allocation containment constants (`RSK-052`, v1 monster-map scale).
pub const MAX_ARCHIVE_COMPRESSED_BYTES: usize = 256 * 1024 * 1024; // 256 MiB
pub const MAX_ARCHIVE_ENTRIES: usize = 1_024;
pub const MAX_TOTAL_DECOMPRESSED_BYTES: u64 = 256 * 1024 * 1024;   // 256 MiB
pub const MAX_SINGLE_FILE_BYTES: u64 = 64 * 1024 * 1024;           // 64 MiB
pub const MAX_HEX_COUNT: usize = 1_048_576;
pub const MAX_PNG_DIMENSION: u32 = 4_096;
pub const MAX_EVENT_CONDITION_DEPTH: u8 = 8;

/// Immutable static topology sanity ceilings (`RSK-041`; runtime LLM budgets owned by `llm_orchestrator` Cut 7).
pub const MAX_STAFF_STAGES: usize = 16;
pub const MAX_THEATERS_PER_POWER: usize = 32;
pub const MAX_MAJOR_POWERS: usize = 32;
pub const MAX_TECH_AFFINITY_BPS: u16 = 20_000;

/// Target-agnostic loader (native + wasm32).
pub fn load_from_zip_bytes(bytes: &[u8]) -> Result<LoadedScenario, ScenarioError>;

/// Native-only unpacked directory loader.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_from_dir(root: &std::path::Path) -> Result<LoadedScenario, ScenarioError>;

/// Pure canonical SHA-256 hash over gameplay structures only (excludes assets).
pub fn compute_bundle_hash(bundle: &ScenarioBundle) -> Result<ScenarioBundleHash, ScenarioError>;

/// Reproducible `.openhex` pack builder (ingests and validates `<dir>` once into `PackSource`, rejects `--out` inside `<dir>`, writes file-only archive atomically).
#[cfg(all(feature = "cli", not(target_arch = "wasm32")))]
pub fn pack_dir_to_openhex(
    dir: &std::path::Path,
    out_path: &std::path::Path,
) -> Result<PackSummary, ScenarioError>;

/// Lowercase 64-char hex SHA-256 digest wrapper (`Display`, `to_hex()`, and manual 64-char lowercase hex `Serialize`/`Deserialize`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScenarioBundleHash(pub [u8; 32]);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PackSummary {
    pub out_path: String,
    pub entry_count: u32,
    pub archive_bytes: u64,
    pub bundle_hash: ScenarioBundleHash,
}
```

#### CLI Interface (`open-hex-scenario`, `--features cli`)
* `open-hex-scenario validate <PATH> [--format text|json]` — auto-detects directory vs. `.openhex`/`.zip` file; exits `0` (valid), `2` (validation/version/asset/graph error), or `3` (I/O or CLI usage error).
* `open-hex-scenario pack <DIR> --out <FILE.openhex> [--format text|json]` — ingests `<DIR>` once into `PackSource`, validates that exact `PackSource`, rejects canonical `--out` resolving inside `<DIR>`, and writes file-only entries directly from the validated `PackSource` via temp-file + atomic rename with lexicographically sorted forward-slash entry paths, fixed DOS timestamp `1980-01-01 00:00:00` (without extended UTC extra fields), normalized `0644` Unix permissions, and fixed Deflate level `6`.

#### Build Pipeline Step 2 Interface (`crates/xtask` -> `packages/protocol-types`)
* `cargo run -p xtask -- codegen`:
  1. Exports `AssetManifest` JSON Schema Draft 2020-12 (`schemars`) -> `packages/protocol-types/generated/schemas/AssetManifest.schema.json`.
  2. Exports `AssetManifest` TypeScript DTOs (`ts-rs` with `TS_RS_IMPORT_EXTENSION = ".js"` in `.cargo/config.toml` `[env]`) -> `packages/protocol-types/generated/ts/`.
  3. Computes deterministic `PROTOCOL_ABI_VERSION` = lowercase hex SHA-256 over a domain-separated, length-framed stream of the sorted `(relative_path, file_bytes)` pairs of strictly the canonical generated JSON schemas and TypeScript DTO files (explicitly excluding `protocol_abi.ts` and `index.ts` to prevent circular self-reference), normalized to forward-slash `/` paths and LF (`\n`) line endings for OS-independent parity.
  4. Emits `PROTOCOL_ABI_VERSION` solely into `packages/protocol-types/generated/ts/protocol_abi.ts` and re-exports it from barrel `packages/protocol-types/generated/ts/index.ts`. Leaf crate `crates/scenario_schema` MUST NOT own, import, or re-export generated `PROTOCOL_ABI_VERSION`; Rust-side `PROTOCOL_ABI_VERSION` emission is deferred to wire-protocol boundary cuts (`tactical_executor` Cut 5 / `wasm_bridge` Cut 14) so downstream wire-protocol changes never trigger codegen mutation in `crates/scenario_schema` (`RSK-126`).
* `cargo run -p xtask -- check`: generates all outputs into memory and compares byte-for-byte against committed files, exiting `1` on any diff (`RSK-126`).
* Committed `packages/protocol-types/package.json` (`"type": "module"`) compiles generated TypeScript via `packages/protocol-types/tsconfig.json` into `dist/` and exposes ESM `"exports"` for `"."` (`{ "types": "./dist/index.d.ts", "import": "./dist/index.js" }`) and `"./schemas/*"` (`"./generated/schemas/*"`), ensuring Node 22 ESM `.js` relative imports resolve cleanly (`RSK-136`).

### 2.3 Core Data Models & File Layout

All deserialized structs carry `#[serde(deny_unknown_fields)]`, use zero raw floating-point fields (`f32`/`f64`) and zero platform-width integers (`usize`/`isize`), and store associative collections exclusively in `BTreeMap` / `BTreeSet` (`CINV-1`, `RSK-077`). Every deserialized map uses a unique-key deserializer so duplicate JSON keys fail with `ErrorCode::DuplicateKey` (matching TOML strictness); explicit `0`-valued entries in `MaterialMap`s are stripped during normalization after slug/non-negativity validation; and order-insensitive collections are stored or sorted canonically prior to hashing.

#### Pack Layout & Root Manifest (`scenario.toml` XOR `scenario.json`)
A valid pack contains either `scenario.toml` or `scenario.json` at archive root (never both). Every other file in the pack must be registered under `files`, referenced as a `.png` atlas inside the optional `assets` manifest, or match one of the exact optional root metadata filenames (`LICENSE`, `NOTICE`, `README.md`); any other unreferenced stray file is rejected. Root `license: Option<String>` and `attribution: Option<String>` remain optional unvalidated plain metadata without SPDX enforcement (Cut 17 still populates `license` in its own pack).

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

#### Canonical `LoadedScenario`, `PackMetadata`, `ScenarioMeta` & `ScenarioBundle`
```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedScenario {
    pub bundle: ScenarioBundle,
    pub bundle_hash: ScenarioBundleHash,     // [u8; 32]
    pub metadata: PackMetadata,              // non-gameplay legal/presentation metadata (excluded from hash)
    pub assets: Option<ValidatedAssets>,     // excluded from bundle_hash (RSK-086)
    pub warnings: Vec<ScenarioWarning>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackMetadata {
    pub display_name: String,
    pub license: Option<String>,
    pub attribution: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScenarioMeta {
    pub scenario_id: String,
    pub schema_version: String,
    pub ruleset_version: String,
    pub canonical_hash_version: String,
    pub calendar: CalendarSpec,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedAssets {
    pub manifest: AssetManifest,
    pub png_blobs: BTreeMap<String, Vec<u8>>, // canonical forward-slash relpath -> verified PNG bytes
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScenarioBundle {
    pub meta: ScenarioMeta,      // strictly gameplay/identity fields (excludes PackFiles, PackMetadata, assets)
    pub map: MapBundle,          // canonicalized sparse hex_overrides: BTreeMap<HexId, HexOverride> + hex_at(HexCoord)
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

#### Core Public Types, `odd-q` Geometry & Serde Tagging Conventions

* **Core Public Types & Slug Disjointness:**
  * `CalendarSpec { start_year: i32, start_month: u8 (1..=12), start_day: u8 (valid day 1..=31 for year/month), days_per_round: u16 (>= 1), max_rounds: u32 (>= 1) }`.
  * `HexCoord { pub x: u16, pub y: u16 }` and `HexId(pub u32)`: all authored hex coordinates in every input domain file (`hex_overrides`, `capital_hex`, `FieldHq`, OOB placements, `deposits`, `convoy_routes`, `HexControlledBy`, `TransferHexes`) use `HexCoord { x, y }` validated against `x < width && y < height`. `HexCoord -> HexId(u32::from(y) * u32::from(width) + u32::from(x))` normalization is scoped explicitly to `MapBundle::hex_overrides` and `EconomySpec::deposit_hexes` (both `BTreeMap<HexId, ...>` serialized with base-10 string keys in ascending numeric `HexId` order for `serde_json`), while `FactionsSpec`, `OobSpec`, `ConvoyRouteDef`, and `EventsSpec` retain validated `HexCoord`.
  * Domain `*Id` Newtypes & `NationId`: all 18 public domain `*Id` types (`WeatherZoneId`, `SeaZoneId`, `SideId`, `MajorPowerId`, `MinorNationId`, `UnitTypeId`, `CommandNodeId`, `UnitId`, `ShipId`, `TaskForceId`, `AirWingId`, `AttachmentId`, `ConvoyRouteId`, `TechTrackId`, `EventId`, `DecisionOptionId`, `StageId`, `RoleId`) are `#[serde(transparent)]` `String` newtypes validated against `^[a-z][a-z0-9_-]{0,63}$` (except `MaterialId` matching `^[a-z][a-z0-9_]{0,31}$`). `NationId` (`#[serde(tag = "kind", rename_all = "snake_case")]`) is `Major { id: MajorPowerId } | Minor { id: MinorNationId }`, and `major_powers` and `minor_nations` keys occupy globally disjoint slug namespaces.
* **Flat-Top `odd-q` Hex Geometry (`y = 0` North, odd `x` shifted south by `+0.5` row):**
  * `HexDir` (`#[serde(rename_all = "snake_case")]`): `N`, `NE`, `SE`, `S`, `SW`, `NW`.
  * Neighbor `(dx, dy)` offsets from `(x, y)`:

| `HexDir` | Even `x` (`x % 2 == 0`) `(dx, dy)` | Odd `x` (`x % 2 == 1`) `(dx, dy)` | Opposite `HexDir` |
| :--- | :--- | :--- | :--- |
| `N` | `(0, -1)` | `(0, -1)` | `S` |
| `NE` | `(+1, -1)` | `(+1, 0)` | `SW` |
| `SE` | `(+1, 0)` | `(+1, +1)` | `NW` |
| `S` | `(0, +1)` | `(0, +1)` | `N` |
| `SW` | `(-1, 0)` | `(-1, +1)` | `NE` |
| `NW` | `(-1, -1)` | `(-1, 0)` | `SE` |

* **Closed Domain Vocabularies & TOML-Compatible Serde Tagging:**
  * Every unit enum uses `#[serde(rename_all = "snake_case")]`: `HexDir`, `TerrainType` (`Ocean`, `Coastal`, `Plains`, `Forest`, `Hills`, `Mountain`, `Desert`, `Marsh`, `Urban`, `Tundra`), `Season` (`Spring`, `Summer`, `Autumn`, `Winter`), `WeatherState` (`Clear`, `MudRain`, `SnowBlizzard`, `RoughSeasStorm`; `[u16; 4]` transition array index order is `[0: Clear, 1: MudRain, 2: SnowBlizzard, 3: RoughSeasStorm]`), `PlayableSide` (`Allies`, `Axis`), `NavalShipClass` (`Surface`, `Capital`, `Carrier`, `Submarine`, `Transport`), and `RoleArchetype` (`CivilianLeadership`, `IntelligenceOffice`, `HighCommand`, `TheaterBranchCommander`).
  * Every data-carrying enum uses `#[serde(tag = "kind", rename_all = "snake_case")]` with struct/unit variants only (zero tuple variants, ensuring JSON/TOML parity): `NationId`, `SideDef`, `CommandNodeKind`, `ConditionExpr`, and `EventEffect`.
* **Declarative Domain Field & Range Contracts:**

  **1. Material & Map (`RawMapSpec` -> `MapBundle`, `HexDef`, `SeaZoneDef`)**
  * *Types & Fields:* `MaterialId(String)` (`^[a-z][a-z0-9_]{0,31}$`), `MaterialMap = BTreeMap<MaterialId, i64>` (`>= 0`, explicit `0`s stripped after validation). `RawMapSpec`: `width: u16 (>= 1)`, `height: u16 (>= 1)`, `default_terrain: TerrainType`, `default_weather_zone: WeatherZoneId`, `#[serde(default)]` `default_sea_zone_id: Option<SeaZoneId>`, `sea_zones: BTreeMap<SeaZoneId, SeaZoneDef>` (`name: String`, `adjacent_sea_zones: BTreeSet<SeaZoneId>`), `hex_overrides: Vec<HexOverride>` (`coord: HexCoord`, plus per-field `#[serde(default)]` on `terrain`, `weather_zone_id`, `sea_zone_id`, `initial_owner: Option<NationId>`, `city_name: Option<String>`, `victory_points: u16`, `civilian_factories: u16`, `military_factories: u16`, `port_level: u8`, `airfield_level: u8`, `depot_level: u8`, `fort_level: u8`, `rail: bool`, `road: bool`, `river_edges: BTreeSet<HexDir>`, `strait_edges: BTreeSet<HexDir>`). Canonical sparse `MapBundle`: `width`, `height`, `default_terrain`, `default_weather_zone`, `default_sea_zone_id`, `sea_zones`, `hex_overrides: BTreeMap<HexId, HexOverride>` (no-op overrides matching map defaults stripped during normalization, base-10 string-key serialization in ascending numeric `HexId` order for hashing), plus a `hex_at(HexCoord) -> Option<HexDef>` accessor (`O(hex_overrides.len())` RAM and hashing; dense arena layout remains in `sim_core` Cut 2).
  * *Static Validation:* `u32::from(width) * u32::from(height) <= 1_048_576` checked before allocation; zero duplicate `hex_overrides` coords; `default_sea_zone_id` is `Some` when `default_terrain` is `Ocean` or `Coastal` and `None` otherwise; all `default_weather_zone`, `default_sea_zone_id`, `weather_zone_id`, `initial_owner`, and `sea_zone_id` refs exist; `sea_zones` adjacency is symmetric, non-self-referential, and closed; `Ocean`/`Coastal` hexes require valid `sea_zone_id` while land hexes require `sea_zone_id == None`; `river_edges`/`strait_edges` are symmetric across `odd-q` neighbors (or rejected on map edge); `Ocean` and `Coastal` are treated uniformly as sea hexes forbidding `initial_owner`, cities, `victory_points > 0`, ports, airfields, depots, forts, rails, roads, and factories (any hex with `civilian_factories > 0 || military_factories > 0` must be a land hex with `initial_owner.is_some()`); every land port (`port_level > 0`) must be adjacent to at least one `Ocean` or `Coastal` hex.

  **2. Weather (`WeatherSpec`)**
  * *Types & Fields:* `zones: BTreeMap<WeatherZoneId, WeatherZoneDef>` (`name: String`, `initial_weather: WeatherState`, `transitions: BTreeMap<Season, [u16; 4]>` in order `[Clear, MudRain, SnowBlizzard, RoughSeasStorm]`).
  * *Static Validation:* Every zone defines all 4 `Season` entries (`Spring`, `Summer`, `Autumn`, `Winter`), each `[u16; 4]` summing (`u32`) to exactly `10_000` basis points (`bps`: 1/100th of 1%, where `10_000 = 100%`) (`CINV-1`).

  **3. 3-Tier Factions (`FactionsSpec`)**
  * *Types & Fields:* `sides: BTreeMap<SideId, SideDef>` (`Playable { side: PlayableSide } | Neutral`); `major_powers: BTreeMap<MajorPowerId, MajorPowerDef>` (`side_id: SideId`, `initial_belligerent: bool`, `initial_morale_bps: u16 (0..=10_000)`, `initial_mobilization_bps: u16 (0..=10_000)`, `capitulation_threshold_bps: u16 (0..=10_000)`, `capital_hex: HexCoord`); `minor_nations: BTreeMap<MinorNationId, MinorNationDef>` (`side_id: SideId`, `controlling_major_power: Option<MajorPowerId>`, `default_command_node_id: Option<CommandNodeId>`, `initial_belligerent: bool`, `#[serde(default)]` `initial_alignment: Option<InitialAlignment>` where `InitialAlignment { side: PlayableSide, bps: u16 (0..=10_000) }`, `initial_morale_bps: u16 (0..=10_000)`, `initial_mobilization_bps: u16 (0..=10_000)`, `capitulation_threshold_bps: u16 (0..=10_000)`, `capital_hex: HexCoord`, `spawnable_midgame: bool`).
  * *Static Validation:* Exactly two playable sides (`Allies`, `Axis`), each with `>= 1` `MajorPower`; `major_powers.len() <= MAX_MAJOR_POWERS` (`32`); `major_powers` and `minor_nations` slugs are globally disjoint; every `MajorPower` references `Allies` or `Axis`; unaligned neutral `MinorNation`s (`controlling_major_power == None`) each occupy a 1:1 isolated `Neutral` `SideId`, have `initial_belligerent == false`, and `default_command_node_id == None` (signaling runtime creation of a minor `TheaterBranchCommand` under the controlling `MajorPower`'s `NationalHighCommand` upon war entry); aligned `MinorNation`s match their `controlling_major_power`'s playable side and specify `default_command_node_id: Some(cmd)` referencing a `TheaterBranchCommand` or `FieldHq` belonging to `controlling_major_power` (never `NationalHighCommand`); `spawnable_midgame == true` minors own zero starting hexes (`HexDef::initial_owner`) and zero active starting units; `capital_hex` exists on land; all `*_bps` fields `<= 10_000`.

  **4. Unit Types (`UnitTypesSpec`)**
  * *Types & Fields:* `ground: BTreeMap<UnitTypeId, GroundUnitTypeDef>` (`max_strength: u16 (> 0)`, `soft_attack: u16`, `hard_attack: u16`, `hardness_bps: u16 (0..=10_000)`, `defense: u16`, `movement_points: u8 (> 0)`, `sensor_range: u8`, `supply_use: u16`, `fuel_use: u16`, `ic_cost: i64 (>= 0)`, `manpower_cost: i64 (>= 0)`, `material_costs: MaterialMap`, `refit_material_costs: MaterialMap`, `tech_track: Option<TechTrackId>`); `naval: BTreeMap<UnitTypeId, NavalShipTypeDef>` (`max_hp: u16 (> 0)`, `surface_attack: u16`, `anti_air: u16`, `asw: u16`, `armor: u16`, `speed_knots: u8 (> 0)`, `range_hexes: u16 (> 0)`, `sensor_range: u8`, `fuel_use: u16`, `ship_class: NavalShipClass`, `amphibious_capacity: u8`, `ic_cost`, `manpower_cost`, `material_costs`, `refit_material_costs`, `tech_track`); `air: BTreeMap<UnitTypeId, AirWingTypeDef>` (`max_strength: u16 (> 0)`, `air_attack: u16`, `ground_attack: u16`, `naval_attack: u16`, `strategic_bombing: u16`, `defense: u16`, `range_hexes: u16 (> 0)`, `sensor_range: u8`, `fuel_use: u16`, `ic_cost`, `manpower_cost`, `material_costs`, `refit_material_costs`, `tech_track`).
  * *Static Validation:* Positive `max_strength`/`max_hp`/`movement_points`/`speed_knots`/`range_hexes`, `hardness_bps <= 10_000`, non-negative costs and `MaterialMap` entries, valid `tech_track` references, and globally unique `UnitTypeId`s across all three domains (`ground`, `naval`, `air`) so `AssetManifest.unit_overrides` keys are unambiguous.

  **5. OOB & Command Trees (`OobSpec`)**
  * *Types & Fields:* `command_nodes: BTreeMap<CommandNodeId, CommandNodeDef>` (`major_power_id: MajorPowerId`, `parent: Option<CommandNodeId>`, `kind: CommandNodeKind` `{ NationalHighCommand, TheaterBranchCommand, FieldHq { hex: HexCoord } }`); `ground_units: BTreeMap<UnitId, GroundUnitPlacement>` (`unit_type_id`, `owner_nation: NationId`, `command_node_id: CommandNodeId`, `hex: HexCoord`, `strength_bps: u16 (1..=10_000)`, `experience_bps: u16 (0..=10_000)`); `port_ships: BTreeMap<ShipId, PortShipPlacement>` (`unit_type_id`, `owner_nation: NationId`, `command_node_id: CommandNodeId`, `port_hex: HexCoord`, `hp_bps: u16 (1..=10_000)`); `task_forces: BTreeMap<TaskForceId, TaskForcePlacement>` (`owner_nation: NationId`, `command_node_id: CommandNodeId`, `sea_hex: HexCoord`, `ships: BTreeMap<ShipId, NavalShipPlacement>` where `NavalShipPlacement { unit_type_id, hp_bps: u16 (1..=10_000) }`); `air_wings: BTreeMap<AirWingId, AirWingPlacement>` (`unit_type_id`, `owner_nation: NationId`, `command_node_id: CommandNodeId`, `airfield_hex: HexCoord`, `strength_bps: u16 (1..=10_000)`); `fixed_attachments: Vec<FixedAttachmentPlacement>` (`id: AttachmentId`, `owner_power: MajorPowerId`, `hex: HexCoord`, `fort_bonus: u8`, `aa_rating: u16`, `coastal_battery: u16`; canonically sorted by `id` with duplicates rejected); `minor_mobilization_forces: BTreeMap<MinorNationId, Vec<MobilizationUnitDef>>` (`MobilizationUnitDef { unit_type_id: UnitTypeId, hex: HexCoord }`, canonically sorted by `(hex.y, hex.x, unit_type_id)` with empty `Vec` entries stripped after validation).
  * *Static Validation:* Only `MajorPower`s own command nodes (`MinorNation` command trees rejected); every `parent` reference belongs to the same `major_power_id` and each `MajorPower` declares exactly `1` `NationalHighCommand` root (`parent: None`) and `<= MAX_THEATERS_PER_POWER` `TheaterBranchCommand` nodes (`parent: NationalHighCommand` -> `FieldHq { hex }` `parent: TheaterBranchCommand`, forbidding `FieldHq -> FieldHq` chains; `FieldHq.hex` on valid land hex); every active placement carries `owner_nation: NationId` and non-optional `command_node_id` referencing a `TheaterBranchCommand` or `FieldHq` (never `NationalHighCommand`) belonging to `owner_nation` (if `Major`) or its `controlling_major_power` (if aligned `Minor`); unaligned neutral and `spawnable_midgame` `MinorNation`s have zero active starting units; `minor_mobilization_forces` entries reference valid unaligned or `spawnable_midgame` minors, valid `unit_type_id`s, and domain-matching land/port/airfield hexes (owned by that minor when unaligned, or domain-matching land/port/airfield hexes for `spawnable_midgame` without requiring turn-0 minor ownership), with max 1 ground unit per hex per minor; at most 1 primary ground unit per hex (`CINV-6`); every `ShipId` globally unique across `port_ships` and `task_forces` (`CINV-6`); non-empty single-owner/single-command-node `task_forces` referencing `UnitTypesSpec::naval` unit types strictly on `Ocean`/`Coastal` hexes; ground units and `fixed_attachments` strictly on land hexes (ports require `port_level > 0`, airfields require `airfield_level > 0`); cross-power basing on another nation's hex requires same playable `Side` and `initial_belligerent == true` (`RSK-121`).

  **6. Economy & Convoys (`RawEconomySpec` -> `EconomySpec`)**
  * *Types & Fields:* `initial_stockpiles: BTreeMap<MajorPowerId, NationEconomyInit>` (`materials: MaterialMap`, `fuel: i64 (>= 0)`, `manpower: i64 (>= 0)`; starting factories reside strictly on owned land `HexDef`s); `factory_rules: FactoryRules` (`ic_per_military_factory: i64 (> 0)`, `input_recipe: MaterialMap`, `conversion_ic_cost: i64 (> 0)`, `min_mobilization_bps_for_conversion: u16 (0..=10_000)`, `new_military_factory_ic_cost: i64 (> 0)`, `mine_build_ic_cost: i64 (> 0)`, `infra_repair_ic_cost: i64 (> 0)`); `RawEconomySpec::deposits: Vec<DepositPlacement>` (`coord: HexCoord`, `yield_per_turn: MaterialMap`, `fuel_yield: i64 (>= 0)`, `starts_developed: bool`) normalized into canonical `EconomySpec::deposit_hexes: BTreeMap<HexId, DepositDef>` (`yield_per_turn`, `fuel_yield`, `starts_developed`, serialized with base-10 string keys in ascending numeric `HexId` order); `convoy_routes: BTreeMap<ConvoyRouteId, ConvoyRouteDef>` (`sender: MajorPowerId`, `receiver: MajorPowerId`, `origin_port: HexCoord`, `dest_port: HexCoord`, `sea_zone_path: Vec<SeaZoneId>`, `materials: MaterialMap`, `fuel: i64 (>= 0)`).
  * *Static Validation:* Complete `initial_stockpiles` entry for every `MajorPowerId` in `FactionsSpec`; non-negative stockpiles, yields, and `MaterialMap`s; positive `FactoryRules` IC fields and `min_mobilization_bps_for_conversion <= 10_000`; zero duplicate `deposits` coords and deposit hexes exist on land; convoy `sender`/`receiver` exist in `FactionsSpec::major_powers`, `origin_port`/`dest_port` have `port_level > 0`, and `sea_zone_path` is a non-empty contiguous path of adjacent `SeaZoneId`s defined in `MapBundle::sea_zones`.

  **7. Hardware R&D (`TechSpec`)**
  * *Types & Fields:* `tracks: BTreeMap<TechTrackId, TechTrackDef>` (`max_tier: u8 (>= 1)`, `tier_costs_ic: Vec<i64>` each `> 0`, `tier_modifiers: Vec<TechTierModifiers>` where `TechTierModifiers { attack_bonus_bps: i32, defense_bonus_bps: i32, movement_bonus: i8, range_bonus: i16, sensor_bonus: i8, ic_efficiency_bps: i32 }`); `national_affinities: BTreeMap<MajorPowerId, BTreeMap<TechTrackId, u16>>` (`0..=20_000` bps; absent keys default to `0`, explicit `0` entries and resulting empty per-power maps stripped after validation).
  * *Static Validation:* `max_tier >= 1`, `tier_costs_ic.len() == usize::from(max_tier)` and `tier_modifiers.len() == usize::from(max_tier)`, all `tier_costs_ic > 0`; `national_affinities` values in `0..=MAX_TECH_AFFINITY_BPS` (`0..=20_000` bps, absent keys defaulting to `0` so zero-affinity nations with zero IC investment align with Cut 8 `economy_and_production`); valid `MajorPowerId` and `TechTrackId` references.

  **8. Declarative Events (`EventsSpec`)**
  * *Types & Fields:* `events: BTreeMap<EventId, DeclarativeEventDef>` (`one_shot: bool`, `condition: ConditionExpr`, `decision_prompt: Option<DecisionSpec>`, `effects: Vec<EventEffect>`); `DecisionSpec { target_major_power: MajorPowerId, prompt_key: String, default_option_id: DecisionOptionId, options: BTreeMap<DecisionOptionId, DecisionOptionDef> }` (`DecisionOptionDef { label_key: String, effects: Vec<EventEffect> }`); `ConditionExpr` (`#[serde(tag = "kind", rename_all = "snake_case")]`): `All { conditions: Vec<ConditionExpr> }`, `Any { conditions: Vec<ConditionExpr> }`, `Not { condition: Box<ConditionExpr> }`, `TurnAtLeast { turn: u32 }`, `DateAtLeast { year: i32, month: u8, day: u8 }`, `HexControlledBy { hex: HexCoord, side: SideId }`, `NationBelligerent { nation: NationId }`, `NationCapitulated { nation: NationId }`, `DecisionFlagSet { flag: String }`, `AlignmentAtLeast { minor_nation: MinorNationId, side: PlayableSide, threshold_bps: u16 }`; `EventEffect` (`#[serde(tag = "kind", rename_all = "snake_case")]`): `SetBelligerent { nation: NationId, belligerent: bool }`, `DeclareWar { aggressor: MajorPowerId, target: NationId }`, `AlignMinor { minor_nation: MinorNationId, controlling_major_power: MajorPowerId }`, `TransferHexes { hexes: Vec<HexCoord>, new_owner: NationId }`, `SpawnMinorNation { minor_nation: MinorNationId, controlling_major_power: MajorPowerId }`, `SpawnUnit { unit: MobilizationUnitDef, owner_nation: NationId, command_node_id: Option<CommandNodeId> }`, `AdjustMorale { nation: NationId, delta_bps: i16 }`, `AdjustMobilization { nation: NationId, delta_bps: i16 }`, `SetDecisionFlag { flag: String, value: bool }`, `GrantResources { major_power: MajorPowerId, materials: MaterialMap, fuel: i64, manpower: i64 }`, `TriggerVictory { winner: PlayableSide }`.
  * *Static Validation:* `ConditionExpr` retains standard `#[serde(tag = "kind")]` deserialization, with leaf depth = `1`, each `All`/`Any`/`Not` wrapper adding `+1`, and max `<= 8` (`MAX_EVENT_CONDITION_DEPTH`) validated post-parse in `validate.rs`; zero executable scripts; `DecisionSpec::target_major_power` exists in `FactionsSpec::major_powers` and `default_option_id` exists in `DecisionSpec::options`; every referenced `HexCoord`, `NationId`, `MajorPowerId`, `MinorNationId`, `SideId`, `UnitTypeId`, and `CommandNodeId` exists; `DeclareWar` forbids same-side targets and `EventsSpec` never mutates an immutable `MajorPower`'s `Side` (`RSK-040`); `TransferHexes::hexes` rejects duplicate coordinates and is canonically sorted by `(y, x)` prior to hashing; `SpawnMinorNation` references a `MinorNation` with `spawnable_midgame == true` (`CINV-6`); `SpawnUnit` validates `unit.unit_type_id`, domain-matching `unit.hex`, and `command_node_id` (`Some(cmd)` belonging to `owner_nation`'s `MajorPower`/`controlling_major_power` for `MajorPower` and pre-aligned `MinorNation`, or `None` strictly for initially unaligned or `spawnable_midgame` `MinorNation` to bind to its runtime minor theater upon alignment/spawn).

  **9. LLM Staff Topology (`RolesSpec`)**
  * *Types & Fields:* `staff_cycle: Vec<StaffStageDef>` (`stage_id: StageId`, `depends_on: BTreeSet<StageId>`, `roles: BTreeSet<RoleArchetype>`; canonically sorted by `stage_id` with duplicates rejected); `power_roles: BTreeMap<MajorPowerId, BTreeMap<RoleId, RoleBindingDef>>` (`archetype: RoleArchetype`, `command_node_id: CommandNodeId`).
  * *Static Validation:* `staff_cycle` is a non-empty DAG (acyclic, valid non-self `depends_on` targets, unique `stage_id`s, non-empty `stage.roles`) with `staff_cycle.len() <= MAX_STAFF_STAGES` (`16`); every `MajorPower` in `FactionsSpec` has a `power_roles` entry (`<= MAX_MAJOR_POWERS = 32`); theater/branch roles per power `<= MAX_THEATERS_PER_POWER` (`32`) and runtime active-LLM power budgets (`max_llm_major_powers`) remain owned by `llm_orchestrator` (Cut 7, `RSK-041`); unique `role_id`s; at most `1` (`0..=1`) role per national archetype (`CivilianLeadership`, `IntelligenceOffice`, `HighCommand`) per `MajorPower` binding strictly to that `MajorPower`'s `NationalHighCommand` node, while every `TheaterBranchCommand` node has a bound `TheaterBranchCommander` role (pairwise-disjoint across that `MajorPower`'s `TheaterBranchCommand` nodes); zero `MinorNation` bindings (`RSK-041`).

#### Cross-Language `AssetManifest` DTO (`codegen`-gated via `schemars` + `ts-rs`)
*Enabling the opt-in `codegen` feature exports JSON Schema and TypeScript DTOs for `AssetManifest` and its nested types via `crates/xtask` without `#[ts(export)]` auto-export test side effects.*
```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
#[serde(deny_unknown_fields)]
pub struct AssetVersion {
    pub major: u16,
    pub minor: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AtlasDef {
    pub path: String, // relative .png path always resolved from pack root
    pub width: u32,   // verified against PNG IHDR (1..=4096)
    pub height: u32,  // verified against PNG IHDR (1..=4096)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpriteRef {
    pub atlas: String, // must exist in AssetManifest::atlases
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,        // x + w <= atlas.width && y + h <= atlas.height
}
```
*Compatible-major unknown-key behavior (`RSK-023`, `RSK-050`, `RSK-145`):* When `asset_manifest_version.major == 1`, override keys in `terrain_overrides`, `unit_overrides`, or `stamp_overrides` that do not match a known terrain/unit-type/stamp key in the scenario emit `ScenarioWarning::UnknownSpriteKey` and are retained or safely ignored so `map_renderer` falls back to procedural NATO art. When `asset_manifest_version.major != 1`, both CLI and library loader return `Err(ScenarioError)` carrying `ErrorCode::VersionMismatch`.

### 2.4 Canonical Hashing & Containment Algorithms

1. **Relative Path Normalization & Containment (`CINV-5`, `RSK-052`, `RSK-060`):**
   * `validate_rel_path(raw: &str) -> Result<String, ScenarioError>` rejects empty strings, leading `/`, trailing `/`, empty segments (`a//b`), ASCII control characters, any `\`, any `:` (rejecting Windows drive letters and schemes), any NUL byte, and any `.` or `..` segment. Only valid UTF-8 normalized forward-slash relative paths are stored, and ASCII case-insensitive path collisions (`Map.json` vs. `map.json`) are rejected across the pack (Windows reserved device-name lists like `CON`/`AUX`/`NUL` are intentionally omitted under trusted-mods v1 scope).
   * When reading from `.openhex`/`.zip`, compressed archive input (`<= 256 MiB`) is checked prior to unpacking, raw entry names are validated via `std::str::from_utf8(entry.name_raw())`, any entry with `entry.is_symlink()` is rejected immediately, standard ZIP directory entries (`entry.is_dir()`) are counted toward `MAX_ARCHIVE_ENTRIES` (`<= 1_024`), validated on their stripped path, checked for symlinks and zero payload size, and skipped from file-map insertion, duplicate normalized or ASCII case-colliding entry names are rejected, and entry count (`<= 1_024`), single-file bytes (`<= 64 MiB`), and cumulative decompressed bytes (`<= 256 MiB`, enforced during read rather than trusting zip header `uncompressed_size`) are checked prior to allocation.
   * When reading from a local directory (`load_from_dir`), OS path separators are normalized `\` → `/` before lookup, only regular files and plain directories are accepted (rejecting symlinks, non-UTF-8 paths, and special files such as FIFOs/sockets/devices), opened files are read via bounded `Read::take`, and the directory walk enforces ASCII case-insensitive collision checks and the same entry/byte caps and stray-file rejection so directory and `.openhex` loads behave identically. Exact root metadata filenames (`LICENSE`, `NOTICE`, `README.md`) are allowlisted past stray-file rejection (while remaining subject to entry count, regular-file containment, single-file, and cumulative byte caps) and are included cleanly by `pack`.
   * When packing (`pack_dir_to_openhex`), `<dir>` is ingested once into an in-memory `PackSource` and validated directly from that exact `PackSource` (preventing TOCTOU drift), canonical `--out` resolving inside `<dir>` is rejected, and file-only entries are written directly from the validated `PackSource` without directory entries or extended UTC zip timestamp extra fields via atomic temp-file + rename.
2. **Pure-Rust PNG Header Validation (`CINV-5`):**
   * Every atlas path must end with `.png` (case-insensitive check rejecting `.svg` or other extensions).
   * Validates minimum length (`>= 24` bytes), exact 8-byte PNG signature (`[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]`), `IHDR` length `== 13` (bytes `8..12`), chunk type `b"IHDR"` (bytes `12..16`), big-endian `width` (`16..20`) and `height` (`20..24`) both within `1..=4_096`, and matching `AtlasDef.width`/`AtlasDef.height` plus in-bounds `SpriteRef` rectangles (`checked_add`).
3. **Canonical `scenario_bundle_hash` (`CINV-1`, `RSK-060`, `RSK-086`):**
   * `ScenarioBundle` contains strictly gameplay data (`ScenarioMeta` excludes `PackFiles`, `display_name`, `license`, `attribution`, `assets`, and any allowlisted root `LICENSE`, `NOTICE`, or `README.md` metadata files, which reside on `LoadedScenario::metadata` / `LoadedScenario::assets` and are excluded from `scenario_bundle_hash`).
   * Prior to hashing, loader normalization applies §2.3's canonicalization rules (`ErrorCode::DuplicateKey` on duplicate JSON map keys, zero-stripping on `MaterialMap`s and `TechSpec::national_affinities`, empty-entry stripping on `minor_mobilization_forces`, sparse `MapBundle::hex_overrides` normalization stripping no-op overrides, `HexCoord`-to-`BTreeMap<HexId, DepositDef>` and `hex_overrides` normalization with canonical base-10 string-key serialization in ascending numeric `HexId` order, and canonical `BTreeMap`/`BTreeSet`/sorted-`Vec` ordering including `TransferHexes::hexes` by `(y, x)` with zero raw floats) so equivalent JSON and TOML packs serialize identically.
   * `compute_bundle_hash(bundle: &ScenarioBundle)` initializes `Sha256::new()`, updates with domain separator `b"open-hex:scenario-bundle:v1\0"`, and streams compact JSON directly over `&ScenarioBundle` via `serde_json::to_writer(&mut sha_writer, bundle)` (where `sha_writer` wraps `Sha256::update` in a 6-line `std::io::Write` adapter for `sha2 0.11`), guaranteeing identical byte streams and digests across Windows, Linux, and `wasm32`.

### 2.5 System Invariants

| Invariant ID | Traceability | Specification |
| :--- | :--- | :--- |
| **INV-1** | `CINV-1`, `RSK-060`, `RSK-086` | Equivalent scenario packs (directory vs. `.openhex`, JSON vs. TOML, differing `AssetManifest`/`PackMetadata`, or allowlisted root `LICENSE`/`NOTICE`/`README.md` docs) must normalize per §2.3 into bit-identical `ScenarioBundle` structures (zero floats, zero `usize`/`isize`, `DuplicateKey` rejection) and produce identical SHA-256 `scenario_bundle_hash` digests computed directly over `&ScenarioBundle` across Windows `x86_64`, Linux `x86_64`, and `wasm32` (§2.4). |
| **INV-2** | `CINV-3` | All manifest and domain structs must enforce `#[serde(deny_unknown_fields)]` to reject embedded LLM `baseUrl`, API keys, bearer tokens, or provider credentials. `ScenarioError` diagnostics MUST emit fixed `ErrorCode` templates with normalized file path and numeric `(line, column)` locations only, never forwarding raw parser error text (`toml::de::Error::message()` or `serde_json::Error` `Display`), source lines, or untrusted scalar/input values. |
| **INV-3** | `CINV-5`, `RSK-016`, `RSK-050`, `RSK-052`, `RSK-145` | Ingestion performs strictly declarative JSON/TOML deserialization (zero YAML, zero executable code, `ConditionExpr` depth `<= 8` validated in `validate.rs`) while enforcing §2.4's relative-path, symlink/special-file/case-collision, directory/ZIP, `PackSource`-backed `pack`, stray-file (`LICENSE`/`NOTICE`/`README.md` allowlisted), pre-allocation cap (`<= 256 MiB` compressed/decompressed, `<= 64 MiB` per file, `<= 1,024` entries, `<= 1,048,576` hexes), PNG-only `IHDR`, and `asset_manifest_version.major == 1` containment rules. |
| **INV-4** | `CINV-6`, `RSK-040`, `RSK-041`, `RSK-051`, `RSK-121` | Every accepted `ScenarioBundle` satisfies §2.3's static structural and referential integrity rules across `CalendarSpec`, 4-season `u32` weather sums, `odd-q` map/port/sea-zone/convoy adjacency (`Ocean`/`Coastal` unowned and facility-free), 3-tier factions (`>= 1` `MajorPower` per playable `Side`), single-root same-power 3-tier command trees (`<= MAX_THEATERS_PER_POWER`, active placements/aligned minor defaults bound strictly to `TheaterBranchCommand`/`FieldHq`), complete `MajorPower`/`TheaterBranchCommand` role coverage (`0..=1` per national archetype) and valid non-empty-role staff DAG within immutable crate ceilings (§2.2, runtime LLM limits owned by `llm_orchestrator` Cut 7), globally unique `UnitTypeId`s and `0..=10_000` bps `hardness_bps`, OOB/mobilization/task-force/cross-power basing (`RSK-121`), owned-land hex factories and `FactoryRules`, `0..=20_000` bps `TechSpec` affinities, and `EventsSpec` `target_major_power`/`SpawnUnit`/`Side`-immutability rules (`RSK-040`). |
| **INV-5** | `RSK-039`, `RSK-079`, `RSK-123`, `RSK-124`, `RSK-127` | `crates/scenario_schema` (`default = []`) builds cleanly on `wasm32-unknown-unknown` with zero C `-sys`, `codegen`, or `cli` (`clap`) dependencies per §2.1 and §2.6, enforces non-test panic-free Clippy deny lints on `src/lib.rs` and `src/bin/open_hex_scenario.rs`, gates `pack` and native integration tests to `not(target_arch = "wasm32")`, and verifies `wasm32` explicitly via `--test wasm_parity`. |
| **INV-6** | `RSK-077`, `RSK-086`, `RSK-126`, `RSK-136` | Exact version equality is enforced on `schema_version`, `ruleset_version`, and `canonical_hash_version`, while leaf crate `crates/scenario_schema` never owns, imports, or re-exports `PROTOCOL_ABI_VERSION`. `crates/xtask` (`codegen`/`check`) computes and drift-checks `PROTOCOL_ABI_VERSION` solely in `packages/protocol-types/generated/ts/` from canonical schemas/DTOs and compiles ESM `./dist/index.js` + `./dist/index.d.ts` verified via `xtask` tests and Node 22 ESM smoke checks (§2.2). |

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
| **`clap`** | `4.6.10` (`features = ["derive"]`, standard `[dependencies]` `optional = true`, enabled solely via `cli = ["dep:clap"]`) | `open-hex-scenario` CLI argument parser (`validate`, `pack`) | https://crates.io/crates/clap |
| **`schemars`** | `1.2.3` (opt-in `codegen` feature only) | JSON Schema Draft 2020-12 export for `AssetManifest` in `xtask` | https://crates.io/crates/schemars |
| **`ts-rs`** | `12.0.1` (opt-in `codegen` feature only; `TS_RS_IMPORT_EXTENSION = ".js"`) | TypeScript ESM DTO export for `AssetManifest` in `xtask` | https://crates.io/crates/ts-rs |
| **`wasm-bindgen` / `wasm-bindgen-cli`** | `0.2.130` (dev-dep + CLI lock) | `wasm32-unknown-unknown` test harness bridge | https://crates.io/crates/wasm-bindgen |
| **`wasm-bindgen-test`** | `0.3.80` (dev-dep, paired with `wasm-bindgen 0.2.130`) | Node 22 LTS `wasm32` hash-parity verification (`RSK-070`, `RSK-078`) | https://crates.io/crates/wasm-bindgen-test |
| **Node.js** | `22 LTS` | `wasm-bindgen-test-runner` host runtime and `@open-hex/protocol-types` ESM smoke verification (`RSK-016`, `RSK-070`, `RSK-136`) | https://nodejs.org/en/about/previous-releases |
| **`pnpm`** | `12.25.1` | Offline monorepo JS/TS workspace package manager (`"packageManager"`, `RSK-039`, `RSK-136`) | https://pnpm.io/ |
| **TypeScript** | `7.0.2` | Compiles `packages/protocol-types/generated/ts/*.ts` into ESM `dist/` (`RSK-136`) | https://www.typescriptlang.org/ |

---

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In-Scope vs. Out-of-Scope Boundaries
* **In Scope:** Root Cargo + pnpm/TypeScript workspace bootstrap, `crates/xtask` + `packages/protocol-types` Step 2 codegen, `crates/scenario_schema` library + `cli` binary, and self-contained synthetic test fixtures (§1.1, §2.1–§2.2, §4.1).
* **Out of Scope (Handled by Later Cuts or Post-v1):**
  * Rust-side `PROTOCOL_ABI_VERSION` codegen emission (deferred to wire-protocol boundary cuts: `tactical_executor` Cut 5 / `wasm_bridge` Cut 14, keeping leaf crate `crates/scenario_schema` free of downstream codegen mutation per `RSK-126`).
  * Runtime `WorldState` instantiation, turn simulation, Fog of War, or PRNG execution (`sim_core`..`turn_engine`).
  * Actual European/Atlantic Theater campaign data files (`europe_atlantic_scenario` Cut 17).
  * WebAssembly JS FFI bindings / `wasm-pack` dual builds (`wasm_bridge` Cut 14).
  * GPU texture decoding, `gl.MAX_TEXTURE_SIZE` clamping, or VRAM budget enforcement (`map_renderer` Cut 15).
  * Proprietary legacy binary map/script importers, YAML manifests, `.svg` mod art overrides, GUI map/scenario editors, and automated schema-migration scripts.

### 3.2 Deferred Options & v1 Scope Simplifications

| Option / Item | Status | Rationale & Architectural Alignment Note |
| :--- | :--- | :--- |
| **SPDX expression validation & `CC-BY-4.0` `attribution`/`NOTICE` enforcement (`RSK-016`, `RSK-060`)** | **Simplified for v1 (Dropped validation; kept optional plain string metadata & root doc allowlist)** | License validation in an open-source loader is not an enforcement boundary (anyone can remove it or spoof strings). Keeping `license` and `attribution` as optional unvalidated plain metadata (while Cut 17 still populates `license` in its own pack) drops the `spdx` dependency and conditional `NOTICE` file enforcement, while §2.3–§2.4 handle optional root `LICENSE`/`NOTICE`/`README.md` allowlisting, hash exclusion, and `RSK-060` OS path normalization/reproducible packing. *Brief sync note:* supersedes `RSK-016` and `RSK-060`'s SPDX/`CC-BY-4.0` validation requirements in `docs/openspec/architecture_brief.md` Section 2 Constraints and Section 5, and aligns Cut 17 (`europe_atlantic_scenario`) Verification Invariant to check presence of plain `license` metadata rather than loader SPDX validation. |
| **Zip compression-ratio cap (`<= 50x`), dedicated PNG count cap, and PNG CRC-32 chunk walker (`RSK-052`)** | **Simplified for v1 (Dropped)** | Under trusted-mods v1 scope, a `<= 50x` ratio cap risks false-positive rejections on valid repetitive hex-map JSON files, PNG count is redundant once entry count and total decompressed bytes are capped (§2.2, §2.4), and `map_renderer` handles corrupted PNG pixel data via browser decode fallback. Retained archive/file/hex containment caps, path/symlink checks, and PNG `IHDR` validation are specified in §2.2–§2.4. *Brief sync note:* supersedes `RSK-052`'s `<= 50x` compression-ratio cap, dedicated PNG count cap, and PNG CRC-32 chunk walker bullets in `docs/openspec/architecture_brief.md` Section 5. |
| **Two-mode `asset_manifest_version` major-mismatch fallback (`RSK-050`, `RSK-145`)** | **Simplified for v1 (Uniform hard rejection)** | v1 only defines asset major version `1`. Uniformly rejecting `major != 1` in both CLI and loader eliminates mode branching and aligns with `RSK-077`'s exact-match policy across all other v1 version headers, while preserving unknown-sprite-key warnings/fallback on `major == 1` (§2.3, `RSK-023`). *Brief sync note:* supersedes `RSK-050` and `RSK-145`'s two-mode `asset_manifest_version` major-mismatch warning/fallback branching in `docs/openspec/architecture_brief.md` Section 5 with uniform hard rejection. |
| **Full PNG `IDAT` pixel decompression via `png` crate** | **Deferred post-v1** | Avoids adding a pixel decoder to `.wasm` and prevents allocating up to 64 MiB transient RGBA buffers per `4096x4096` atlas inside 32-bit WASM linear memory; `map_renderer` decodes PNGs in the browser and falls back to procedural NATO art on decode error. |
| **Multi-file splitting per single domain (e.g. `events = ["a.toml", "b.toml"]`)** | **Deferred post-v1** | One file path per domain module in `PackFiles` keeps manifest resolution and error attribution simple for v1 while still letting authors pick JSON or TOML per domain. |
| **Automated schema-migration tooling & minor-bump default elision (`RSK-015`, `RSK-077`)** | **Deferred post-v1** | v1 locks exact version equality (`schema_version`, `ruleset_version`, `canonical_hash_version`) with `#[serde(deny_unknown_fields)]`. |

---

## 4. Implementation Plan & Verification Strategy

### 4.1 Target Files Delta Table

All target files listed below are **`NEW`** in this cut. Feature flags and pinned crate versions follow §2.6; CLI flags, `.openhex` packing parameters, and `xtask` Step 2 codegen rules follow §2.2.

| Target File | Scope / Architectural Delta |
| :--- | :--- |
| `Cargo.toml` | Root virtual Cargo workspace (`default-members = ["crates/scenario_schema"]`) and pinned `[workspace.dependencies]` (§2.1, §2.6). |
| `Cargo.lock` | Committed offline Cargo dependency lockfile (§4.3.1). |
| `rust-toolchain.toml` | Pins Rust `1.100.1`, `wasm32-unknown-unknown`, `clippy`, and `rustfmt` (§2.6). |
| `.cargo/config.toml` | Configures `wasm-bindgen-test-runner` (`RSK-078`) and `[env] TS_RS_IMPORT_EXTENSION = ".js"` (`RSK-136`). |
| `crates/scenario_schema/Cargo.toml` | Crate manifest (`default = []`, `codegen`, `cli`, `autobins = false`, explicit `[[bin]]` and `[[test]] cli_integration`, `wasm32` dev-deps) (§2.1, §2.6). |
| `crates/scenario_schema/src/lib.rs` | Non-test panic-free Clippy deny lints, §2.2 version/cap/topology/affinity constants, native `cli`-gated `mod pack;`, and public API exports (§2.1–§2.2). |
| `crates/scenario_schema/src/error.rs` | `ScenarioError`, `ErrorCode` (`DuplicateKey`), and `ScenarioWarning` with fixed `ErrorCode` template messages and location-only diagnostics (§2.5 `INV-2`). |
| `crates/scenario_schema/src/types/mod.rs` | Root manifest, metadata, bundle, core coordinate/`#[serde(transparent)]` `*Id`/direction types, manual hex `ScenarioBundleHash`, and `LoadedScenario` types (§2.2–§2.3). |
| `crates/scenario_schema/src/types/map.rs` | `TerrainType`, `Season`, `WeatherState`, `SeaZoneDef`, `HexOverride`, `RawMapSpec` -> sparse `MapBundle` (`default_sea_zone_id`, `hex_overrides`, `hex_at`) / `HexDef`, `odd-q` helpers, and `WeatherSpec` (§2.3). |
| `crates/scenario_schema/src/types/factions.rs` | 3-tier `FactionsSpec` and `RolesSpec` types (§2.3). |
| `crates/scenario_schema/src/types/oob.rs` | `UnitTypesSpec` (`NavalShipClass`) and `OobSpec` command-tree, placement, attachment, and `minor_mobilization_forces` types (§2.3). |
| `crates/scenario_schema/src/types/economy_events.rs` | `RawEconomySpec` -> `EconomySpec`, `TechSpec`, and `EventsSpec` (`#[serde(tag = "kind")]` `ConditionExpr`, `EventEffect`, `DecisionSpec`) types (§2.3). |
| `crates/scenario_schema/src/types/assets.rs` | `AssetManifest`, `AssetVersion`, `AtlasDef`, and `SpriteRef` with opt-in `codegen` derives (§2.3, §2.6). |
| `crates/scenario_schema/src/source.rs` | `PackSource`, `validate_rel_path`, pure-Rust `zip` extraction, and native regular-file/bounded directory ingestion (§2.4). |
| `crates/scenario_schema/src/loader.rs` | `load_from_zip_bytes` and native `load_from_dir`: manifest/version gate, fixed-template non-reflecting parser diagnostics (§2.5 `INV-2`), root doc allowlist, canonical normalization (no-op `hex_overrides`, zero `national_affinities`, empty `minor_mobilization_forces`, `TransferHexes` sorting), and sparse `MapBundle` construction (§2.3–§2.4). |
| `crates/scenario_schema/src/validate.rs` | Static structural, graph, topology-ceiling, basing, economy/event (including post-parse `ConditionExpr` depth `<= 8`), and PNG `IHDR` validator enforcing §2.3 and §2.5 `INV-3`/`INV-4`. |
| `crates/scenario_schema/src/hash.rs` | Streaming compact JSON SHA-256 `compute_bundle_hash` over `&ScenarioBundle` (§2.4 `CINV-1`). |
| `crates/scenario_schema/src/pack.rs` | Native `cli`-gated `pack_dir_to_openhex` writing reproducible `.openhex` archives atomically from a single validated `PackSource` (§2.2, §2.4). |
| `crates/scenario_schema/src/bin/open_hex_scenario.rs` | `cli`-gated `open-hex-scenario` binary (`validate`, `pack`) with `wasm32` `compile_error!` guard and non-test panic-free Clippy lints (§2.2, §2.5 `INV-5`). |
| `package.json` | Root pnpm workspace manifest for `@open-hex/protocol-types` build and Node 22 ESM smoke checks (§2.2, §2.6). |
| `pnpm-workspace.yaml` | Declares `packages/*` workspace topology for offline `pnpm-lock.yaml` resolution. |
| `pnpm-lock.yaml` | Pinned offline lockfile for root TypeScript and `packages/protocol-types`. |
| `crates/xtask/Cargo.toml` | Standalone build-helper crate enabling `scenario_schema/codegen`, excluded from `default-members` (§2.1, §2.6). |
| `crates/xtask/src/main.rs` | Implements `codegen` and `check` in `packages/protocol-types/generated/` without mutating `crates/scenario_schema` (§2.2). |
| `crates/xtask/tests/codegen_and_drift.rs` | Verifies §2.5 `INV-6` (`PROTOCOL_ABI_VERSION`, `.js` ESM imports, clean `check`, Exit `1` drift). |
| `packages/protocol-types/package.json` | ESM package (`"type": "module"`) exposing `./dist/index.js` + `./dist/index.d.ts` and `./generated/schemas/*` (§2.2). |
| `packages/protocol-types/tsconfig.json` | TypeScript ESM config (`NodeNext`, declarations, `outDir: "./dist"`) compiling `generated/ts/*.ts` (§2.2, `RSK-136`). |
| `packages/protocol-types/generated/schemas/AssetManifest.schema.json` | Generated JSON Schema Draft 2020-12 for `AssetManifest` (§2.2). |
| `packages/protocol-types/generated/ts/AssetManifest.ts` | Generated ESM TypeScript DTO for `AssetManifest` (§2.2). |
| `packages/protocol-types/generated/ts/AssetVersion.ts` | Generated ESM TypeScript DTO for `AssetVersion` (§2.2). |
| `packages/protocol-types/generated/ts/AtlasDef.ts` | Generated ESM TypeScript DTO for `AtlasDef` (§2.2). |
| `packages/protocol-types/generated/ts/SpriteRef.ts` | Generated ESM TypeScript DTO for `SpriteRef` (§2.2). |
| `packages/protocol-types/generated/ts/protocol_abi.ts` | Generated deterministic `PROTOCOL_ABI_VERSION` constant (§2.2, `RSK-126`). |
| `packages/protocol-types/generated/ts/index.ts` | Generated ESM barrel re-exporting DTOs and `PROTOCOL_ABI_VERSION` (§2.2). |
| `crates/scenario_schema/tests/common/mod.rs` | Synthetic valid/mutated fixture builders (target-agnostic in-memory `.openhex` helpers; native-gated filesystem helpers). |
| `crates/scenario_schema/tests/hash_and_determinism.rs` | Native (`not(wasm32)`) suite verifying §2.5 `INV-1`, `INV-6`, and `G-1` (including zero-affinity, empty-mobilization, and `TransferHexes` equivalence). |
| `crates/scenario_schema/tests/validation_and_containment.rs` | Native (`not(wasm32)`) suite verifying §2.5 `INV-2`, `INV-3`, `INV-4`, `G-2`, and `G-3`. |
| `crates/scenario_schema/tests/cli_integration.rs` | Native `cli`-gated suite verifying `CUJ-1`–`CUJ-4` and `G-5`. |
| `crates/scenario_schema/tests/wasm_parity.rs` | `wasm32` `wasm-bindgen-test` suite (`--test wasm_parity`) verifying `INV-1`, `INV-5`, `G-1`, and `G-4` on Node 22 LTS. |

### 4.2 Invariant & Requirement Coverage Table

All verification checks in this cut use **Deterministic Assertion** policy (`Eval Scope: None`, §4.3.2).

| Requirement / Invariant | Primary Verification Tier | Target Verification File |
| :--- | :--- | :--- |
| **INV-1 / G-1** (§1.3, §2.5) | `unit` | `crates/scenario_schema/tests/hash_and_determinism.rs`, `crates/scenario_schema/tests/wasm_parity.rs` |
| **INV-2 / G-2** (§1.3, §2.5) | `unit` | `crates/scenario_schema/tests/validation_and_containment.rs` |
| **INV-3 / G-2** (§1.3, §2.5) | `unit` | `crates/scenario_schema/tests/validation_and_containment.rs`, `crates/scenario_schema/tests/wasm_parity.rs` |
| **INV-4 / G-3** (§1.3, §2.5) | `unit` | `crates/scenario_schema/tests/validation_and_containment.rs` |
| **INV-5 / G-4** (§1.3, §2.5) | `linter`, `probe` | `crates/scenario_schema/Cargo.toml`, `crates/scenario_schema/src/lib.rs`, `crates/scenario_schema/src/bin/open_hex_scenario.rs`, `crates/scenario_schema/tests/wasm_parity.rs` |
| **INV-6 / G-6** (§1.3, §2.5) | `unit`, `probe` | `crates/scenario_schema/tests/hash_and_determinism.rs`, `crates/xtask/tests/codegen_and_drift.rs` |
| **G-5** (§1.3, §2.2) | `unit` | `crates/scenario_schema/tests/cli_integration.rs` |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Hermetic Offline Verification Plan
All checks execute offline against pinned `Cargo.lock`, `pnpm-lock.yaml`, and `rust-toolchain.toml` (`1.100.1`) with zero network calls or external services:

1. **Native Workspace Build & Unit/Integration Tests (`RSK-124`, `RSK-127`):**
   * `cargo test` (workspace `default-members`, excluding `crates/xtask`)
   * `cargo test -p scenario_schema --features cli`
2. **`wasm32` Target Compilation & Dependency Isolation Probes (`RSK-039`, `RSK-079`, `RSK-127`):**
   * `cargo check --target wasm32-unknown-unknown -p scenario_schema`
   * `cargo tree -p scenario_schema --target wasm32-unknown-unknown` — assert zero occurrences of `schemars`, `ts-rs`, `clap`, or any C `*-sys` crate.
3. **`wasm32` Determinism & Panic-Free Verification (`CINV-1`, `RSK-070`, `RSK-078`):**
   * `cargo test --target wasm32-unknown-unknown -p scenario_schema --test wasm_parity` (via `.cargo/config.toml` `wasm-bindgen-test-runner` on Node 22 LTS using `wasm-bindgen-cli 0.2.130`), asserting `scenario_bundle_hash` parity against native golden vectors and panic-free `Err` returns.
4. **Static Linters & Formatting (`RSK-123`):**
   * `cargo fmt --all -- --check`
   * `cargo clippy --all-targets -- -D warnings`
   * `cargo clippy --target wasm32-unknown-unknown -p scenario_schema -- -D warnings`
   * `cargo clippy -p scenario_schema --features cli --all-targets -- -D warnings` (enforcing §2.1 non-test panic-free lints on `src/lib.rs` and `src/bin/open_hex_scenario.rs`)
   * `cargo clippy -p xtask --all-targets -- -D warnings`
5. **Codegen Drift Gate, TypeScript Compilation & Node 22 ESM Smoke Test (`RSK-126`, `RSK-136`):**
   * `cargo test -p xtask`
   * `cargo run -p xtask -- check` (asserting zero drift per §2.2 with zero mutations to `crates/scenario_schema`)
   * `pnpm install --offline --frozen-lockfile`
   * `pnpm --filter @open-hex/protocol-types exec tsc -p tsconfig.json`
   * `pnpm --filter @open-hex/protocol-types exec node --input-type=module -e "import { PROTOCOL_ABI_VERSION } from '@open-hex/protocol-types'; if (!/^[0-9a-f]{64}$/.test(PROTOCOL_ABI_VERSION)) process.exit(1);"`

#### 4.3.2 Behavioral Evaluation Harness Architecture
`Eval Scope: None (Purely Deterministic Cut — Verified 100% via Hermetic Unit Tests and Static Linters)`
