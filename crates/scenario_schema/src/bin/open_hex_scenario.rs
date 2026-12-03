#![cfg_attr(
    not(test),
    deny(
        clippy::panic,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented
    )
)]

//! Native CLI binary (`open-hex-scenario`) for validating scenario packs and writing
//! reproducible `.openhex` archives with strictly non-reflecting diagnostics.

#[cfg(target_arch = "wasm32")]
compile_error!("open-hex-scenario CLI is native-only");

use std::ffi::OsStr;
use std::fs::Metadata;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

use clap::error::ErrorKind;
use clap::{Parser, Subcommand, ValueEnum};
use serde::Serialize;

use scenario_schema::{
    ErrorCode, LoadedScenario, MAX_ARCHIVE_COMPRESSED_BYTES, PackSummary, ScenarioBundleHash,
    ScenarioError, ScenarioWarning, load_from_dir, load_from_zip_bytes, pack_dir_to_openhex,
};

const EXIT_CODE_SUCCESS: u8 = 0;
const EXIT_CODE_IO_OR_USAGE: u8 = 3;

#[derive(Debug, Parser)]
#[command(
    name = "open-hex-scenario",
    version,
    about = "Validate and package open-hex scenario packs"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Validate an unpacked scenario directory or packed .openhex/.zip archive.
    Validate {
        /// Path to an unpacked scenario directory or .openhex archive file.
        path: PathBuf,
        /// Output format (`text` or `json`).
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },
    /// Validate an unpacked scenario directory and write a reproducible .openhex archive.
    Pack {
        /// Path to the unpacked scenario directory.
        dir: PathBuf,
        /// Output path for the generated .openhex archive.
        #[arg(long, value_name = "FILE.openhex")]
        out: PathBuf,
        /// Output format (`text` or `json`).
        #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
        format: OutputFormat,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum OutputFormat {
    Text,
    Json,
}

#[derive(Debug, Serialize)]
struct ValidateSuccessJson<'a> {
    ok: bool,
    scenario_id: &'a str,
    display_name: &'a str,
    schema_version: &'a str,
    ruleset_version: &'a str,
    canonical_hash_version: &'a str,
    bundle_hash: ScenarioBundleHash,
    warnings: &'a [ScenarioWarning],
}

impl<'a> ValidateSuccessJson<'a> {
    fn from_loaded(loaded: &'a LoadedScenario) -> Self {
        Self {
            ok: true,
            scenario_id: &loaded.bundle.meta.scenario_id,
            display_name: &loaded.metadata.display_name,
            schema_version: &loaded.bundle.meta.schema_version,
            ruleset_version: &loaded.bundle.meta.ruleset_version,
            canonical_hash_version: &loaded.bundle.meta.canonical_hash_version,
            bundle_hash: loaded.bundle_hash,
            warnings: &loaded.warnings,
        }
    }
}

#[derive(Debug, Serialize)]
struct PackSuccessJson<'a> {
    ok: bool,
    out_path: &'a str,
    entry_count: u32,
    archive_bytes: u64,
    bundle_hash: ScenarioBundleHash,
    warnings: &'a [ScenarioWarning],
}

impl<'a> PackSuccessJson<'a> {
    fn from_summary(summary: &'a PackSummary) -> Self {
        Self {
            ok: true,
            out_path: &summary.out_path,
            entry_count: summary.entry_count,
            archive_bytes: summary.archive_bytes,
            bundle_hash: summary.bundle_hash,
            warnings: &summary.warnings,
        }
    }
}

#[derive(Debug, Serialize)]
struct ErrorEnvelopeJson<'a> {
    ok: bool,
    error: &'a ScenarioError,
}

const FALLBACK_JSON_SERIALIZE_ERROR: &str =
    r#"{"ok":false,"error":{"code":"IO_ERROR","message":"failed to serialize JSON output"}}"#;

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(parsed_cli) => parsed_cli,
        Err(clap_error) => {
            return handle_clap_error(&clap_error, raw_args_request_json(std::env::args_os()));
        }
    };

    match cli.command {
        Command::Validate { path, format } => match run_validate(&path) {
            Ok(loaded_scenario) => emit_validate_success(&loaded_scenario, format),
            Err(scenario_error) => emit_runtime_error(&scenario_error, format, false),
        },
        Command::Pack { dir, out, format } => match pack_dir_to_openhex(&dir, &out) {
            Ok(pack_summary) => emit_pack_success(&pack_summary, format),
            Err(scenario_error) => emit_runtime_error(&scenario_error, format, true),
        },
    }
}

/// Maps `clap::Error` to deterministic CLI exit codes (`REV-016`, `REV-055`).
///
/// - `DisplayHelp` and `DisplayVersion` print clap's help/version output and exit `0`.
/// - All other argument errors emit strictly non-reflecting diagnostics on `stderr` and exit `3`
///   (never clap's default exit `2` and never reflecting user argument values).
fn handle_clap_error(clap_error: &clap::Error, json_requested: bool) -> ExitCode {
    match clap_error.kind() {
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
            let _ = clap_error.print();
            ExitCode::SUCCESS
        }
        _ => {
            let usage_error = ScenarioError::from_code(ErrorCode::UsageError);
            let mut stderr = io::stderr().lock();
            if json_requested {
                let _ = write_json_line(
                    &mut stderr,
                    &ErrorEnvelopeJson {
                        ok: false,
                        error: &usage_error,
                    },
                );
            } else {
                let _ = writeln!(stderr, "Error: {usage_error}");
                let _ = writeln!(
                    stderr,
                    "Hint: Run 'open-hex-scenario --help' to inspect valid subcommands and flags."
                );
            }
            ExitCode::from(EXIT_CODE_IO_OR_USAGE)
        }
    }
}

/// Scans raw CLI arguments (before any `--` terminator) for `--format json` or `--format=json`.
fn raw_args_request_json<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut json_requested = false;
    let mut arg_iter = args.into_iter().skip(1);
    while let Some(arg) = arg_iter.next() {
        let raw_arg = arg.as_ref();
        if raw_arg == OsStr::new("--") {
            break;
        }
        if let Some(arg_str) = raw_arg.to_str()
            && let Some(format_value) = arg_str.strip_prefix("--format=")
        {
            json_requested = format_value == "json";
            continue;
        }
        if raw_arg == OsStr::new("--format")
            && let Some(format_value) = arg_iter.next()
        {
            json_requested = format_value.as_ref() == OsStr::new("json");
        }
    }
    json_requested
}

/// Returns `true` when `path` explicitly ends with a directory indicator (trailing separator
/// or trailing `.` component) so regular files passed as `pack.openhex/` fail with `IoError`.
fn path_expects_dir(path: &Path) -> bool {
    let raw_bytes = path.as_os_str().as_encoded_bytes();
    let ends_with_separator = raw_bytes
        .last()
        .is_some_and(|&byte| byte == b'/' || (cfg!(windows) && byte == b'\\'));
    let ends_with_dot =
        raw_bytes.ends_with(b"/.") || (cfg!(windows) && raw_bytes.ends_with(b"\\."));
    ends_with_separator || ends_with_dot
}

/// Strips trailing separators and trailing `.` components from non-root paths so
/// `std::fs::symlink_metadata` inspects the entry itself rather than dereferencing a symlink
/// or Windows NTFS junction (`REV-014`, `CODE-004`).
///
/// Explicitly pops trailing [`Component::CurDir`] entries (while keeping at least one component)
/// so Windows verbatim paths such as `\\?\C:\tmp\root_junction\.` normalize cleanly to
/// `\\?\C:\tmp\root_junction`.
fn normalize_path_for_lstat(path: &Path) -> PathBuf {
    let mut components: Vec<Component<'_>> = path.components().collect();
    while components.len() > 1 && matches!(components.last(), Some(Component::CurDir)) {
        components.pop();
    }
    components.into_iter().collect()
}

/// Auto-detects unpacked directory vs. `.openhex`/`.zip` file and validates it (`REV-016`, `REV-037`).
fn run_validate(path: &Path) -> Result<LoadedScenario, ScenarioError> {
    let expects_dir = path_expects_dir(path);
    let normalized_path = normalize_path_for_lstat(path);

    let entry_metadata = std::fs::symlink_metadata(&normalized_path)
        .map_err(|_| ScenarioError::from_code(ErrorCode::IoError))?;

    if is_symlink_or_reparse(&entry_metadata) {
        return Err(ScenarioError::from_code(ErrorCode::SymlinkRejected));
    }

    if entry_metadata.is_dir() {
        load_from_dir(&normalized_path)
    } else if entry_metadata.is_file() {
        if expects_dir {
            return Err(ScenarioError::from_code(ErrorCode::IoError));
        }
        let archive_bytes = read_bounded_archive(&normalized_path)?;
        load_from_zip_bytes(&archive_bytes)
    } else {
        Err(ScenarioError::from_code(ErrorCode::SymlinkRejected))
    }
}

/// Reads an archive file strictly bounded by `MAX_ARCHIVE_COMPRESSED_BYTES` (`REV-037`).
fn read_bounded_archive(path: &Path) -> Result<Vec<u8>, ScenarioError> {
    let archive_file =
        std::fs::File::open(path).map_err(|_| ScenarioError::from_code(ErrorCode::IoError))?;
    let opened_metadata = archive_file
        .metadata()
        .map_err(|_| ScenarioError::from_code(ErrorCode::IoError))?;
    if !opened_metadata.is_file() || is_symlink_or_reparse(&opened_metadata) {
        return Err(ScenarioError::from_code(ErrorCode::SymlinkRejected));
    }
    if opened_metadata.len() > MAX_ARCHIVE_COMPRESSED_BYTES as u64 {
        return Err(ScenarioError::new(
            ErrorCode::SizeLimitExceeded,
            "scenario archive exceeds maximum compressed size limit",
        ));
    }

    let read_limit = (MAX_ARCHIVE_COMPRESSED_BYTES as u64).saturating_add(1);
    let mut archive_bytes = Vec::new();
    archive_file
        .take(read_limit)
        .read_to_end(&mut archive_bytes)
        .map_err(|_| ScenarioError::from_code(ErrorCode::IoError))?;

    if archive_bytes.len() > MAX_ARCHIVE_COMPRESSED_BYTES {
        return Err(ScenarioError::new(
            ErrorCode::SizeLimitExceeded,
            "scenario archive exceeds maximum compressed size limit",
        ));
    }

    Ok(archive_bytes)
}

/// Returns `true` if `metadata` represents a symlink or (on Windows) a reparse point.
fn is_symlink_or_reparse(metadata: &Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if (metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return true;
        }
    }
    false
}

/// Formats a successful `validate` result to `stdout`, returning Exit `3` on write failure (`CODE-003`).
fn emit_validate_success(loaded: &LoadedScenario, format: OutputFormat) -> ExitCode {
    let mut stdout = io::stdout().lock();
    let summary = ValidateSuccessJson::from_loaded(loaded);
    ExitCode::from(emit_validate_success_to(&mut stdout, &summary, format))
}

fn emit_validate_success_to<W: Write>(
    out: &mut W,
    summary: &ValidateSuccessJson<'_>,
    format: OutputFormat,
) -> u8 {
    let write_succeeded = match format {
        OutputFormat::Json => write_json_line(out, summary).is_ok(),
        OutputFormat::Text => write_validate_text(out, summary).is_ok(),
    };
    if write_succeeded {
        EXIT_CODE_SUCCESS
    } else {
        EXIT_CODE_IO_OR_USAGE
    }
}

/// Formats a successful `pack` result to `stdout`, returning Exit `3` on write failure (`CODE-003`).
fn emit_pack_success(summary: &PackSummary, format: OutputFormat) -> ExitCode {
    let mut stdout = io::stdout().lock();
    ExitCode::from(emit_pack_success_to(&mut stdout, summary, format))
}

fn emit_pack_success_to<W: Write>(out: &mut W, summary: &PackSummary, format: OutputFormat) -> u8 {
    let write_succeeded = match format {
        OutputFormat::Json => {
            let envelope = PackSuccessJson::from_summary(summary);
            write_json_line(out, &envelope).is_ok()
        }
        OutputFormat::Text => write_pack_text(out, summary).is_ok(),
    };
    if write_succeeded {
        EXIT_CODE_SUCCESS
    } else {
        EXIT_CODE_IO_OR_USAGE
    }
}

/// Routes runtime errors per `REV-055`:
/// - `--format json` Exit `2` and runtime Exit `3` error envelopes -> `stdout`.
/// - `--format text` errors -> `stderr` (with modder reassurance on `pack` failure per `REV-017`).
fn emit_runtime_error(
    scenario_error: &ScenarioError,
    format: OutputFormat,
    is_pack: bool,
) -> ExitCode {
    let exit_code =
        u8::try_from(scenario_error.code.cli_exit_code()).unwrap_or(EXIT_CODE_IO_OR_USAGE);
    match format {
        OutputFormat::Json => {
            let mut stdout = io::stdout().lock();
            let _ = write_json_line(
                &mut stdout,
                &ErrorEnvelopeJson {
                    ok: false,
                    error: scenario_error,
                },
            );
        }
        OutputFormat::Text => {
            let mut stderr = io::stderr().lock();
            let _ = write_error_text(&mut stderr, scenario_error, is_pack);
        }
    }
    ExitCode::from(exit_code)
}

/// Serializes `value` as a single JSON line and writes it to `out`, propagating both
/// serialization and I/O write failures as `Err(())` (`CODE-003`).
fn write_json_line<W: Write, T: Serialize>(out: &mut W, value: &T) -> Result<(), ()> {
    match serde_json::to_string(value) {
        Ok(json_line) => writeln!(out, "{json_line}").map_err(|_| ()),
        Err(_) => {
            let _ = writeln!(out, "{FALLBACK_JSON_SERIALIZE_ERROR}");
            Err(())
        }
    }
}

fn write_validate_text<W: Write>(out: &mut W, summary: &ValidateSuccessJson<'_>) -> io::Result<()> {
    writeln!(
        out,
        "Scenario valid: {} ({})",
        summary.display_name, summary.scenario_id
    )?;
    writeln!(out, "  Schema version:         {}", summary.schema_version)?;
    writeln!(out, "  Ruleset version:        {}", summary.ruleset_version)?;
    writeln!(
        out,
        "  Canonical hash version: {}",
        summary.canonical_hash_version
    )?;
    writeln!(out, "  Bundle hash:            {}", summary.bundle_hash)?;
    write_warnings_text(out, summary.warnings)
}

fn write_pack_text<W: Write>(out: &mut W, summary: &PackSummary) -> io::Result<()> {
    writeln!(out, "Scenario packed successfully.")?;
    writeln!(out, "  Output path:   {}", summary.out_path)?;
    writeln!(out, "  Entry count:   {}", summary.entry_count)?;
    writeln!(out, "  Archive bytes: {}", summary.archive_bytes)?;
    writeln!(out, "  Bundle hash:   {}", summary.bundle_hash)?;
    write_warnings_text(out, &summary.warnings)
}

fn write_warnings_text<W: Write>(out: &mut W, warnings: &[ScenarioWarning]) -> io::Result<()> {
    if warnings.is_empty() {
        return writeln!(out, "  Warnings:               none");
    }
    writeln!(out, "  Warnings ({}):", warnings.len())?;
    for warning in warnings {
        match warning {
            ScenarioWarning::UnknownSpriteKey { section, index } => {
                writeln!(
                    out,
                    "    - Unknown sprite override key in {} (entry #{index}): unrecognized keys safely fall back to procedural NATO counters at runtime, or may indicate a typo in your asset manifest.",
                    section.as_str()
                )?;
            }
        }
    }
    Ok(())
}

/// Formats a strictly non-reflecting plain-English diagnostic for `stderr` (`REV-017`, `CODE-007`).
fn write_error_text<W: Write>(
    out: &mut W,
    scenario_error: &ScenarioError,
    is_pack: bool,
) -> io::Result<()> {
    if is_pack {
        writeln!(out, "Scenario packaging failed: {scenario_error}")?;
        writeln!(out, "The output .openhex file was NOT created or modified.")?;
    } else {
        writeln!(out, "Scenario validation failed: {scenario_error}")?;
    }
    if scenario_error
        .field_path
        .as_deref()
        .is_some_and(|field_path| field_path.contains('['))
    {
        writeln!(
            out,
            "Note: [N] denotes the 0-based alphabetically sorted entry index."
        )?;
    }
    writeln!(out, "Hint: {}", corrective_hint(scenario_error.code))
}

/// Returns a plain-English, strictly static corrective hint for modders (`REV-017`).
const fn corrective_hint(code: ErrorCode) -> &'static str {
    match code {
        ErrorCode::MissingManifest => {
            "Add either scenario.toml or scenario.json at the root of your scenario pack."
        }
        ErrorCode::AmbiguousManifest => {
            "Keep only one root manifest file (scenario.toml or scenario.json, not both)."
        }
        ErrorCode::VersionMismatch => {
            "Set schema_version, ruleset_version, and canonical_hash_version to \"1.0\" (and asset_manifest_version.major to 1 if using assets)."
        }
        ErrorCode::UnsupportedFormat => {
            "Use .json or .toml for scenario data files and .png for sprite atlases."
        }
        ErrorCode::PathInvalid => {
            "Use clean relative forward-slash paths with no leading slash, backslashes, drive letters, or '..' segments."
        }
        ErrorCode::SymlinkRejected => {
            "Replace symbolic links, Windows reparse points/junctions, and special files with regular files and directories."
        }
        ErrorCode::CaseCollision => {
            "Rename colliding files so every pack path is unique even on case-insensitive filesystems."
        }
        ErrorCode::DuplicateEntry => {
            "Ensure every file path appears only once in the archive or scenario directory."
        }
        ErrorCode::StrayFile => {
            "Reference every pack file from scenario manifest 'files' or the asset manifest, or remove unreferenced files (only LICENSE, NOTICE, and README.md are allowlisted at pack root)."
        }
        ErrorCode::SizeLimitExceeded => {
            "Reduce file or archive sizes to stay within the 64 MiB single-file and 256 MiB total pack limits."
        }
        ErrorCode::EntryLimitExceeded => {
            "Reduce the total number of files and directories in the pack to 1,024 or fewer."
        }
        ErrorCode::DuplicateKey => {
            "Remove duplicate keys within JSON objects or TOML tables so every key is defined once."
        }
        ErrorCode::UnknownField => {
            "Remove unrecognized keys or embedded credentials; all scenario files reject unknown fields."
        }
        ErrorCode::ParseError => {
            "Fix syntax, value types, or identifier slug formatting at the reported file and location."
        }
        ErrorCode::InvalidAsset => {
            "Ensure each atlas is a valid PNG (1..=4096 px) matching manifest width/height and that all sprite rectangles are non-empty and in bounds."
        }
        ErrorCode::ValidationFailed => {
            "Review the reported domain field and fix the structural, graph, or gameplay rule violation."
        }
        ErrorCode::IoError => {
            "Verify that the target path and parent directory exist and that you have filesystem permission."
        }
        ErrorCode::UsageError => {
            "Run 'open-hex-scenario --help' to check command usage and ensure --out points to a regular file outside the scenario directory."
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scenario_schema::AssetOverrideSection;

    /// Always-failing `io::Write` sink used to test broken-pipe / I/O write error handling (`CODE-003`).
    struct FailingWriter;

    impl Write for FailingWriter {
        fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
            Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "simulated broken pipe",
            ))
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "simulated broken pipe",
            ))
        }
    }

    fn sample_validate_summary<'a>(warnings: &'a [ScenarioWarning]) -> ValidateSuccessJson<'a> {
        ValidateSuccessJson {
            ok: true,
            scenario_id: "europe_mini",
            display_name: "Europe Mini Test",
            schema_version: "1.0",
            ruleset_version: "1.0",
            canonical_hash_version: "1.0",
            bundle_hash: ScenarioBundleHash([0xcd; 32]),
            warnings,
        }
    }

    fn sample_pack_summary() -> PackSummary {
        PackSummary {
            out_path: "out.openhex".to_owned(),
            entry_count: 10,
            archive_bytes: 2048,
            bundle_hash: ScenarioBundleHash([0xab; 32]),
            warnings: vec![ScenarioWarning::UnknownSpriteKey {
                section: AssetOverrideSection::UnitOverrides,
                index: 2,
            }],
        }
    }

    #[test]
    fn raw_args_json_detection_handles_flag_forms_and_terminator() {
        assert!(raw_args_request_json([
            "open-hex-scenario",
            "validate",
            "--bad-flag",
            "--format",
            "json"
        ]));
        assert!(raw_args_request_json([
            "open-hex-scenario",
            "pack",
            "--format=json",
            "dir"
        ]));
        assert!(!raw_args_request_json([
            "open-hex-scenario",
            "validate",
            "--format",
            "text"
        ]));
        assert!(!raw_args_request_json([
            "open-hex-scenario",
            "validate",
            "--",
            "--format",
            "json"
        ]));
    }

    #[test]
    fn failing_writer_propagates_errors_and_returns_exit_code_3() {
        let warnings = vec![];
        let validate_summary = sample_validate_summary(&warnings);
        let pack_summary = sample_pack_summary();
        let pack_envelope = PackSuccessJson::from_summary(&pack_summary);

        // Direct write helpers must return `Err` on write failure (never silently ignore).
        assert!(write_json_line(&mut FailingWriter, &validate_summary).is_err());
        assert!(write_json_line(&mut FailingWriter, &pack_envelope).is_err());
        assert!(write_validate_text(&mut FailingWriter, &validate_summary).is_err());
        assert!(write_pack_text(&mut FailingWriter, &pack_summary).is_err());

        // Factored emit helpers must return Exit 3 on write failure in BOTH json and text modes.
        assert_eq!(
            emit_validate_success_to(&mut FailingWriter, &validate_summary, OutputFormat::Json),
            EXIT_CODE_IO_OR_USAGE
        );
        assert_eq!(
            emit_validate_success_to(&mut FailingWriter, &validate_summary, OutputFormat::Text),
            EXIT_CODE_IO_OR_USAGE
        );
        assert_eq!(
            emit_pack_success_to(&mut FailingWriter, &pack_summary, OutputFormat::Json),
            EXIT_CODE_IO_OR_USAGE
        );
        assert_eq!(
            emit_pack_success_to(&mut FailingWriter, &pack_summary, OutputFormat::Text),
            EXIT_CODE_IO_OR_USAGE
        );

        // Succeeding writer returns Exit 0 in both modes.
        let mut ok_buf = Vec::new();
        assert_eq!(
            emit_validate_success_to(&mut ok_buf, &validate_summary, OutputFormat::Json),
            EXIT_CODE_SUCCESS
        );
        assert_eq!(
            emit_validate_success_to(&mut ok_buf, &validate_summary, OutputFormat::Text),
            EXIT_CODE_SUCCESS
        );
        assert_eq!(
            emit_pack_success_to(&mut ok_buf, &pack_summary, OutputFormat::Json),
            EXIT_CODE_SUCCESS
        );
        assert_eq!(
            emit_pack_success_to(&mut ok_buf, &pack_summary, OutputFormat::Text),
            EXIT_CODE_SUCCESS
        );
    }
}
