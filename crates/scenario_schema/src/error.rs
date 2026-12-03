//! Strictly non-reflecting typed diagnostics (`INV-2` / `CINV-3`).

use std::fmt;

use serde::Serialize;

/// Closed enumeration of all failure classes emitted by `scenario_schema`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    MissingManifest,
    AmbiguousManifest,
    VersionMismatch,
    UnsupportedFormat,
    PathInvalid,
    SymlinkRejected,
    CaseCollision,
    DuplicateEntry,
    StrayFile,
    SizeLimitExceeded,
    EntryLimitExceeded,
    DuplicateKey,
    UnknownField,
    ParseError,
    InvalidAsset,
    ValidationFailed,
    IoError,
    UsageError,
}

impl ErrorCode {
    /// Returns the canonical `SCREAMING_SNAKE_CASE` code label.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MissingManifest => "MISSING_MANIFEST",
            Self::AmbiguousManifest => "AMBIGUOUS_MANIFEST",
            Self::VersionMismatch => "VERSION_MISMATCH",
            Self::UnsupportedFormat => "UNSUPPORTED_FORMAT",
            Self::PathInvalid => "PATH_INVALID",
            Self::SymlinkRejected => "SYMLINK_REJECTED",
            Self::CaseCollision => "CASE_COLLISION",
            Self::DuplicateEntry => "DUPLICATE_ENTRY",
            Self::StrayFile => "STRAY_FILE",
            Self::SizeLimitExceeded => "SIZE_LIMIT_EXCEEDED",
            Self::EntryLimitExceeded => "ENTRY_LIMIT_EXCEEDED",
            Self::DuplicateKey => "DUPLICATE_KEY",
            Self::UnknownField => "UNKNOWN_FIELD",
            Self::ParseError => "PARSE_ERROR",
            Self::InvalidAsset => "INVALID_ASSET",
            Self::ValidationFailed => "VALIDATION_FAILED",
            Self::IoError => "IO_ERROR",
            Self::UsageError => "USAGE_ERROR",
        }
    }

    /// Returns a fixed, non-reflecting default diagnostic message for this code.
    pub const fn default_message(self) -> &'static str {
        match self {
            Self::MissingManifest => "scenario pack is missing scenario.toml or scenario.json",
            Self::AmbiguousManifest => {
                "scenario pack contains both scenario.toml and scenario.json"
            }
            Self::VersionMismatch => {
                "scenario pack version header does not match supported version"
            }
            Self::UnsupportedFormat => "file format or extension is not supported",
            Self::PathInvalid => "invalid or disallowed relative path",
            Self::SymlinkRejected => {
                "symbolic links, reparse points, and special files are not allowed"
            }
            Self::CaseCollision => {
                "ASCII case-insensitive path collision detected in scenario pack"
            }
            Self::DuplicateEntry => "duplicate archive entry detected in scenario pack",
            Self::StrayFile => "unreferenced stray file detected in scenario pack",
            Self::SizeLimitExceeded => "scenario pack or file exceeds containment size limit",
            Self::EntryLimitExceeded => "scenario pack exceeds maximum entry count limit",
            Self::DuplicateKey => "duplicate key detected in scenario data file",
            Self::UnknownField => "unknown or disallowed field detected in scenario data file",
            Self::ParseError => "failed to parse scenario data file",
            Self::InvalidAsset => "asset manifest or PNG atlas validation failed",
            Self::ValidationFailed => "scenario static validation failed",
            Self::IoError => "filesystem or archive I/O operation failed",
            Self::UsageError => "invalid CLI invocation or output path",
        }
    }

    /// Maps this error code to the deterministic `open-hex-scenario` CLI exit code
    /// (`3` for I/O or CLI usage errors; `2` for validation, containment, parse, and asset errors).
    pub const fn cli_exit_code(self) -> i32 {
        match self {
            Self::IoError | Self::UsageError => 3,
            Self::MissingManifest
            | Self::AmbiguousManifest
            | Self::VersionMismatch
            | Self::UnsupportedFormat
            | Self::PathInvalid
            | Self::SymlinkRejected
            | Self::CaseCollision
            | Self::DuplicateEntry
            | Self::StrayFile
            | Self::SizeLimitExceeded
            | Self::EntryLimitExceeded
            | Self::DuplicateKey
            | Self::UnknownField
            | Self::ParseError
            | Self::InvalidAsset
            | Self::ValidationFailed => 2,
        }
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Strictly non-reflecting scenario error (`INV-2`, `REV-028`, `REV-048`, `REV-055`, `REV-071`).
///
/// Callers MUST NEVER forward raw parser, I/O, or ZIP `Display` strings, rejected file paths,
/// unvalidated user map keys, or unknown field names into any field of this struct.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[error("{}", format_scenario_error(*code, message, file.as_deref(), *line, *column, field_path.as_deref()))]
pub struct ScenarioError {
    pub code: ErrorCode,
    pub message: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field_path: Option<String>,
}

impl ScenarioError {
    /// Creates a new `ScenarioError` with a fixed static message.
    pub const fn new(code: ErrorCode, message: &'static str) -> Self {
        Self {
            code,
            message,
            file: None,
            line: None,
            column: None,
            field_path: None,
        }
    }

    /// Creates a new `ScenarioError` using `code.default_message()`.
    pub const fn from_code(code: ErrorCode) -> Self {
        Self::new(code, code.default_message())
    }

    /// Attaches a validated normalized pack-relative file path (or static slot label).
    ///
    /// Callers MUST NOT pass raw unvalidated paths that failed `validate_rel_path`.
    pub fn with_file(mut self, file: impl Into<String>) -> Self {
        self.file = Some(file.into());
        self
    }

    /// Attaches 1-based line and column numbers.
    pub const fn with_location(mut self, line: Option<u32>, column: Option<u32>) -> Self {
        self.line = line;
        self.column = column;
        self
    }

    /// Attaches a static schema field path (optionally containing numeric indices or
    /// already-validated known-domain IDs only).
    ///
    /// Callers MUST NOT include rejected unknown field names, unvalidated user keys,
    /// or unknown sprite keys (`REV-071`).
    pub fn with_field_path(mut self, field_path: impl Into<String>) -> Self {
        self.field_path = Some(field_path.into());
        self
    }
}

fn format_scenario_error(
    code: ErrorCode,
    message: &'static str,
    file: Option<&str>,
    line: Option<u32>,
    column: Option<u32>,
    field_path: Option<&str>,
) -> String {
    let mut out = format!("[{}]", code.as_str());
    if let Some(f) = file {
        out.push_str(" file=");
        out.push_str(f);
    }
    if let Some(l) = line {
        out.push_str(&format!(" line={l}"));
    }
    if let Some(c) = column {
        out.push_str(&format!(" col={c}"));
    }
    if let Some(fp) = field_path {
        out.push_str(" field=");
        out.push_str(fp);
    }
    out.push_str(": ");
    out.push_str(message);
    out
}

/// Static override table identifier for non-reflecting asset warnings (`REV-015`, `REV-071`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetOverrideSection {
    TerrainOverrides,
    UnitOverrides,
    StampOverrides,
}

impl AssetOverrideSection {
    /// Returns the canonical snake_case section name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TerrainOverrides => "terrain_overrides",
            Self::UnitOverrides => "unit_overrides",
            Self::StampOverrides => "stamp_overrides",
        }
    }
}

impl fmt::Display for AssetOverrideSection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Closed, strictly non-reflecting scenario warnings (`INV-2`, `REV-015`, `REV-071`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScenarioWarning {
    /// An override entry in a `major == 1` `AssetManifest` did not match any known
    /// terrain, unit type, or canonical stamp key. The raw key string is never echoed;
    /// `index` is the 0-based lexicographical position within `section`.
    UnknownSpriteKey {
        section: AssetOverrideSection,
        index: u32,
    },
}
