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

#[cfg(target_arch = "wasm32")]
compile_error!("open-hex-scenario CLI is native-only");

use std::ffi::OsStr;
use std::fs::Metadata;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::error::ErrorKind;
use clap::{Parser, Subcommand, ValueEnum};
use serde::Serialize;

use scenario_schema::{
    ErrorCode, LoadedScenario, MAX_ARCHIVE_COMPRESSED_BYTES, PackSummary, ScenarioBundleHash,
    ScenarioError, ScenarioWarning, load_from_dir, load_from_zip_bytes, pack_dir_to_openhex,
};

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

#[derive(Debug, Serialize)]
struct PackSuccessJson<'a> {
    ok: bool,
    out_path: &'a str,
    entry_count: u32,
    archive_bytes: u64,
    bundle_hash: ScenarioBundleHash,
    warnings: &'a [ScenarioWarning],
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
        Ok(cli) => cli,
        Err(err) => return handle_clap_error(&err, raw_args_request_json(std::env::args_os())),
    };

    match cli.command {
        Command::Validate { path, format } => match run_validate(&path) {
            Ok(loaded) => emit_validate_success(&loaded, format),
            Err(err) => emit_runtime_error(&err, format, false),
        },
        Command::Pack { dir, out, format } => match pack_dir_to_openhex(&dir, &out) {
            Ok(summary) => emit_pack_success(&summary, format),
            Err(err) => emit_runtime_error(&err, format, true),
        },
    }
}

/// Maps `clap::Error` to deterministic CLI exit codes (`REV-016`, `REV-055`).
///
/// - `DisplayHelp` and `DisplayVersion` print clap's help/version output and exit `0`.
/// - All other argument errors emit strictly non-reflecting diagnostics on `stderr` and exit `3`
///   (never clap's default exit `2` and never reflecting user argument values).
fn handle_clap_error(err: &clap::Error, json_requested: bool) -> ExitCode {
    match err.kind() {
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
            let _ = err.print();
            ExitCode::SUCCESS
        }
        _ => {
            let usage_err = ScenarioError::from_code(ErrorCode::UsageError);
            let mut stderr = io::stderr().lock();
            if json_requested {
                let _ = write_json_line(
                    &mut stderr,
                    &ErrorEnvelopeJson {
                        ok: false,
                        error: &usage_err,
                    },
                );
            } else {
                let _ = writeln!(stderr, "Error: {usage_err}");
                let _ = writeln!(
                    stderr,
                    "Hint: Run 'open-hex-scenario --help' to inspect valid subcommands and flags."
                );
            }
            ExitCode::from(3)
        }
    }
}

/// Scans raw CLI arguments (before any `--` terminator) for `--format json` or `--format=json`.
fn raw_args_request_json<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut requested = false;
    let mut iter = args.into_iter().skip(1);
    while let Some(arg) = iter.next() {
        let os = arg.as_ref();
        if os == OsStr::new("--") {
            break;
        }
        if let Some(s) = os.to_str()
            && let Some(val) = s.strip_prefix("--format=")
        {
            requested = val == "json";
            continue;
        }
        if os == OsStr::new("--format")
            && let Some(value) = iter.next()
        {
            requested = value.as_ref() == OsStr::new("json");
        }
    }
    requested
}

/// Returns `true` when `path` explicitly ends with a directory indicator (trailing separator
/// or trailing `.` component) so regular files passed as `pack.openhex/` fail with `IoError`.
fn path_expects_dir(path: &Path) -> bool {
    let bytes = path.as_os_str().as_encoded_bytes();
    let ends_with_sep = bytes
        .last()
        .is_some_and(|&b| b == b'/' || (cfg!(windows) && b == b'\\'));
    let ends_with_dot = bytes.ends_with(b"/.") || (cfg!(windows) && bytes.ends_with(b"\\."));
    ends_with_sep || ends_with_dot
}

/// Strips trailing separators and trailing `.` components from non-root paths so
/// `std::fs::symlink_metadata` inspects the entry itself rather than dereferencing a symlink
/// or Windows NTFS junction (`REV-014`).
fn normalize_path_for_lstat(path: &Path) -> PathBuf {
    path.components().collect()
}

/// Auto-detects unpacked directory vs. `.openhex`/`.zip` file and validates it (`REV-016`, `REV-037`).
fn run_validate(path: &Path) -> Result<LoadedScenario, ScenarioError> {
    let expects_dir = path_expects_dir(path);
    let normalized = normalize_path_for_lstat(path);

    let meta = std::fs::symlink_metadata(&normalized)
        .map_err(|_| ScenarioError::from_code(ErrorCode::IoError))?;

    if is_symlink_or_reparse(&meta) {
        return Err(ScenarioError::from_code(ErrorCode::SymlinkRejected));
    }

    if meta.is_dir() {
        load_from_dir(&normalized)
    } else if meta.is_file() {
        if expects_dir {
            return Err(ScenarioError::from_code(ErrorCode::IoError));
        }
        let bytes = read_bounded_archive(&normalized)?;
        load_from_zip_bytes(&bytes)
    } else {
        Err(ScenarioError::from_code(ErrorCode::SymlinkRejected))
    }
}

/// Reads an archive file strictly bounded by `MAX_ARCHIVE_COMPRESSED_BYTES` (`REV-037`).
fn read_bounded_archive(path: &Path) -> Result<Vec<u8>, ScenarioError> {
    let file =
        std::fs::File::open(path).map_err(|_| ScenarioError::from_code(ErrorCode::IoError))?;
    if let Ok(open_meta) = file.metadata() {
        if !open_meta.is_file() {
            return Err(ScenarioError::from_code(ErrorCode::SymlinkRejected));
        }
        if open_meta.len() > MAX_ARCHIVE_COMPRESSED_BYTES as u64 {
            return Err(ScenarioError::new(
                ErrorCode::SizeLimitExceeded,
                "scenario archive exceeds maximum compressed size limit",
            ));
        }
    }

    let cap_plus_one = (MAX_ARCHIVE_COMPRESSED_BYTES as u64).saturating_add(1);
    let mut bytes = Vec::new();
    file.take(cap_plus_one)
        .read_to_end(&mut bytes)
        .map_err(|_| ScenarioError::from_code(ErrorCode::IoError))?;

    if bytes.len() > MAX_ARCHIVE_COMPRESSED_BYTES {
        return Err(ScenarioError::new(
            ErrorCode::SizeLimitExceeded,
            "scenario archive exceeds maximum compressed size limit",
        ));
    }

    Ok(bytes)
}

/// Returns `true` if `meta` represents a symlink or (on Windows) a reparse point.
fn is_symlink_or_reparse(meta: &Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return true;
        }
    }
    false
}

fn emit_validate_success(loaded: &LoadedScenario, format: OutputFormat) -> ExitCode {
    let mut stdout = io::stdout().lock();
    match format {
        OutputFormat::Json => {
            let envelope = ValidateSuccessJson {
                ok: true,
                scenario_id: &loaded.bundle.meta.scenario_id,
                display_name: &loaded.metadata.display_name,
                schema_version: &loaded.bundle.meta.schema_version,
                ruleset_version: &loaded.bundle.meta.ruleset_version,
                canonical_hash_version: &loaded.bundle.meta.canonical_hash_version,
                bundle_hash: loaded.bundle_hash,
                warnings: &loaded.warnings,
            };
            if write_json_line(&mut stdout, &envelope).is_ok() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(3)
            }
        }
        OutputFormat::Text => {
            let _ = write_validate_text(&mut stdout, loaded);
            ExitCode::SUCCESS
        }
    }
}

fn emit_pack_success(summary: &PackSummary, format: OutputFormat) -> ExitCode {
    let mut stdout = io::stdout().lock();
    match format {
        OutputFormat::Json => {
            let envelope = PackSuccessJson {
                ok: true,
                out_path: &summary.out_path,
                entry_count: summary.entry_count,
                archive_bytes: summary.archive_bytes,
                bundle_hash: summary.bundle_hash,
                warnings: &summary.warnings,
            };
            if write_json_line(&mut stdout, &envelope).is_ok() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(3)
            }
        }
        OutputFormat::Text => {
            let _ = write_pack_text(&mut stdout, summary);
            ExitCode::SUCCESS
        }
    }
}

/// Routes runtime errors per `REV-055`:
/// - `--format json` Exit `2` and runtime Exit `3` error envelopes -> `stdout`.
/// - `--format text` errors -> `stderr` (with modder reassurance on `pack` failure per `REV-017`).
fn emit_runtime_error(err: &ScenarioError, format: OutputFormat, is_pack: bool) -> ExitCode {
    let exit_code = u8::try_from(err.code.cli_exit_code()).unwrap_or(3);
    match format {
        OutputFormat::Json => {
            let mut stdout = io::stdout().lock();
            let _ = write_json_line(
                &mut stdout,
                &ErrorEnvelopeJson {
                    ok: false,
                    error: err,
                },
            );
        }
        OutputFormat::Text => {
            let mut stderr = io::stderr().lock();
            let _ = write_error_text(&mut stderr, err, is_pack);
        }
    }
    ExitCode::from(exit_code)
}

fn write_json_line<W: Write, T: Serialize>(out: &mut W, value: &T) -> Result<(), ()> {
    match serde_json::to_string(value) {
        Ok(line) => {
            let _ = writeln!(out, "{line}");
            Ok(())
        }
        Err(_) => {
            let _ = writeln!(out, "{FALLBACK_JSON_SERIALIZE_ERROR}");
            Err(())
        }
    }
}

fn write_validate_text<W: Write>(out: &mut W, loaded: &LoadedScenario) -> io::Result<()> {
    writeln!(
        out,
        "Scenario valid: {} ({})",
        loaded.metadata.display_name, loaded.bundle.meta.scenario_id
    )?;
    writeln!(
        out,
        "  Schema version:         {}",
        loaded.bundle.meta.schema_version
    )?;
    writeln!(
        out,
        "  Ruleset version:        {}",
        loaded.bundle.meta.ruleset_version
    )?;
    writeln!(
        out,
        "  Canonical hash version: {}",
        loaded.bundle.meta.canonical_hash_version
    )?;
    writeln!(out, "  Bundle hash:            {}", loaded.bundle_hash)?;
    write_warnings_text(out, &loaded.warnings)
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

fn write_error_text<W: Write>(out: &mut W, err: &ScenarioError, is_pack: bool) -> io::Result<()> {
    if is_pack {
        writeln!(out, "Scenario packaging failed: {err}")?;
        writeln!(out, "The output .openhex file was NOT created or modified.")?;
    } else {
        writeln!(out, "Scenario validation failed: {err}")?;
    }
    writeln!(out, "Hint: {}", corrective_hint(err.code))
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
    fn clap_defaults_format_to_text_and_maps_unknown_flag_to_usage_exit_3() {
        let parsed =
            Cli::try_parse_from(["open-hex-scenario", "validate", "my_pack"]).expect("parse");
        match parsed.command {
            Command::Validate { path, format } => {
                assert_eq!(path, PathBuf::from("my_pack"));
                assert_eq!(format, OutputFormat::Text);
            }
            Command::Pack { .. } => panic!("expected validate subcommand"),
        }

        let parsed_pack =
            Cli::try_parse_from(["open-hex-scenario", "pack", "my_dir", "--out", "my.openhex"])
                .expect("parse pack");
        match parsed_pack.command {
            Command::Pack { dir, out, format } => {
                assert_eq!(dir, PathBuf::from("my_dir"));
                assert_eq!(out, PathBuf::from("my.openhex"));
                assert_eq!(format, OutputFormat::Text);
            }
            Command::Validate { .. } => panic!("expected pack subcommand"),
        }

        let err = Cli::try_parse_from([
            "open-hex-scenario",
            "validate",
            "--unknown-secret=sk_live_canary123",
            "--format",
            "json",
        ])
        .expect_err("unknown flag must fail");
        assert!(!matches!(
            err.kind(),
            ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
        ));
    }

    #[test]
    fn text_formatting_explains_nato_fallback_and_pack_reassurance() {
        let mut buf = Vec::new();
        let summary = PackSummary {
            out_path: "out.openhex".to_owned(),
            entry_count: 10,
            archive_bytes: 2048,
            bundle_hash: ScenarioBundleHash([0xab; 32]),
            warnings: vec![ScenarioWarning::UnknownSpriteKey {
                section: AssetOverrideSection::UnitOverrides,
                index: 2,
            }],
        };
        write_pack_text(&mut buf, &summary).expect("format pack text");
        let rendered = String::from_utf8(buf).expect("utf8");
        assert!(rendered.contains("out.openhex"));
        assert!(rendered.contains("procedural NATO counters"));
        assert!(rendered.contains("unit_overrides"));

        let mut err_buf = Vec::new();
        let err = ScenarioError::from_code(ErrorCode::ValidationFailed);
        write_error_text(&mut err_buf, &err, true).expect("format pack error");
        let err_rendered = String::from_utf8(err_buf).expect("utf8");
        assert!(err_rendered.contains("NOT created or modified"));
        assert!(err_rendered.contains("Hint:"));
    }

    #[test]
    fn error_envelope_json_shape_matches_locked_contract() {
        let err = ScenarioError::new(
            ErrorCode::UsageError,
            "invalid CLI invocation or output path",
        );
        let mut buf = Vec::new();
        write_json_line(
            &mut buf,
            &ErrorEnvelopeJson {
                ok: false,
                error: &err,
            },
        )
        .expect("serialize json");
        let val: serde_json::Value = serde_json::from_slice(&buf).expect("valid json");
        assert_eq!(val["ok"], serde_json::Value::Bool(false));
        assert_eq!(val["error"]["code"], serde_json::json!("USAGE_ERROR"));
        assert_eq!(
            val["error"]["message"],
            serde_json::json!("invalid CLI invocation or output path")
        );
    }

    #[test]
    fn validate_rejects_regular_file_with_trailing_separator_and_normalizes_lstat_paths() {
        assert_eq!(
            normalize_path_for_lstat(Path::new("my_link/")),
            PathBuf::from("my_link")
        );
        assert_eq!(
            normalize_path_for_lstat(Path::new("my_link/.")),
            PathBuf::from("my_link")
        );
        assert!(path_expects_dir(Path::new("pack.openhex/")));
        assert!(path_expects_dir(Path::new("pack.openhex/.")));
        assert!(!path_expects_dir(Path::new("pack.openhex")));
        #[cfg(windows)]
        {
            assert_eq!(
                normalize_path_for_lstat(Path::new(r"my_link\")),
                PathBuf::from("my_link")
            );
            assert!(path_expects_dir(Path::new(r"pack.openhex\")));
            assert!(path_expects_dir(Path::new(r"pack.openhex\.")));
        }

        let dir =
            std::env::temp_dir().join(format!("open_hex_cli_trailing_sep_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let file_path = dir.join("pack.openhex");
        std::fs::write(&file_path, b"not-a-dir").expect("write temp file");

        let mut with_slash = file_path.as_os_str().to_os_string();
        with_slash.push("/");
        let err = run_validate(Path::new(&with_slash))
            .expect_err("regular file with trailing slash must fail");
        assert_eq!(err.code, ErrorCode::IoError);

        let mut with_dot = file_path.as_os_str().to_os_string();
        with_dot.push("/.");
        let err_dot = run_validate(Path::new(&with_dot))
            .expect_err("regular file with trailing /. must fail");
        assert_eq!(err_dot.code, ErrorCode::IoError);

        #[cfg(windows)]
        {
            let mut with_backslash = file_path.as_os_str().to_os_string();
            with_backslash.push(r"\");
            let err_bs = run_validate(Path::new(&with_backslash))
                .expect_err("regular file with trailing backslash must fail");
            assert_eq!(err_bs.code, ErrorCode::IoError);
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
