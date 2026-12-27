//! CLI entry point for workspace `protocol-types` and Rust `protocol_abi.rs` codegen and
//! drift verification (`design.md` §2.3.5).

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use xtask::{
    XtaskError, check_all_targets, default_out_dir, default_rust_abi_file, write_all_targets,
};

/// Supported `xtask` CLI subcommands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Subcommand {
    /// Regenerate and sync protocol schemas, TypeScript DTOs, and Rust `PROTOCOL_ABI_VERSION`.
    Codegen,
    /// Verify byte-for-byte parity of generated artifacts on disk without mutating them.
    Check,
}

/// Parsed command-line invocation.
#[derive(Debug, PartialEq, Eq)]
enum ParsedCli {
    /// Execute `subcommand` with optional target path overrides.
    Run {
        subcommand: Subcommand,
        out_dir: Option<PathBuf>,
        rust_abi_file: Option<PathBuf>,
    },
    /// Print CLI usage and exit 0.
    Help,
}

/// Static CLI usage guide printed on `-h`/`--help` and CLI parsing errors.
const USAGE: &str = "\
Usage:
  cargo run -p xtask -- codegen [--out-dir <DIR>] [--rust-abi-file <FILE>]
  cargo run -p xtask -- check [--out-dir <DIR>] [--rust-abi-file <FILE>]

Commands:
  codegen   Generate JSON Schema, TypeScript DTOs, protocol_abi.ts, index.ts, and
            Rust PROTOCOL_ABI_VERSION into the selected targets (defaults:
            packages/protocol-types/generated and
            crates/tactical_executor/src/protocol_abi.rs).
            WARNING: `codegen --out-dir <DIR>` takes exclusive ownership of
            <DIR>/schemas and <DIR>/ts and prunes any unrecognized files or
            subdirectories inside those two folders.
  check     Generate outputs in memory and verify exact file-set and byte-for-byte
            parity against selected targets, exiting 1 on any drift.

Options:
  --out-dir <DIR>         Override TypeScript/schema output directory (passing only
                          `--out-dir` skips the Rust ABI file).
  --rust-abi-file <FILE>  Override Rust PROTOCOL_ABI_VERSION output file (passing
                          only `--rust-abi-file` still processes the default
                          packages/protocol-types/generated directory).
  -h, --help              Print this help message.
";

/// Parses a single path-valued CLI option (either `--flag <VALUE>` or `--flag=<VALUE>`).
fn assign_path_flag(
    flag_name: &str,
    slot: &mut Option<PathBuf>,
    raw_value: OsString,
) -> Result<(), String> {
    if slot.is_some() {
        return Err(format!("duplicate `{flag_name}` flag"));
    }
    if raw_value.is_empty() {
        return Err(format!("`{flag_name}` path must not be empty"));
    }
    *slot = Some(PathBuf::from(raw_value));
    Ok(())
}

/// Parses CLI arguments after `argv[0]` into a [`ParsedCli`] command or a usage error message.
fn parse_args<I>(args: I) -> Result<ParsedCli, String>
where
    I: IntoIterator<Item = OsString>,
{
    let mut arg_iter = args.into_iter();
    let mut subcommand: Option<Subcommand> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut rust_abi_file: Option<PathBuf> = None;

    while let Some(raw_arg) = arg_iter.next() {
        let Some(arg_str) = raw_arg.to_str() else {
            return Err("unrecognized non-UTF-8 argument".to_string());
        };

        match arg_str {
            "-h" | "--help" => return Ok(ParsedCli::Help),
            "codegen" => {
                if subcommand.is_some() {
                    return Err("unexpected extra subcommand `codegen`".to_string());
                }
                subcommand = Some(Subcommand::Codegen);
            }
            "check" => {
                if subcommand.is_some() {
                    return Err("unexpected extra subcommand `check`".to_string());
                }
                subcommand = Some(Subcommand::Check);
            }
            "--out-dir" => {
                let value = arg_iter
                    .next()
                    .ok_or_else(|| "missing directory path after `--out-dir`".to_string())?;
                assign_path_flag("--out-dir", &mut out_dir, value)?;
            }
            "--rust-abi-file" => {
                let value = arg_iter
                    .next()
                    .ok_or_else(|| "missing file path after `--rust-abi-file`".to_string())?;
                assign_path_flag("--rust-abi-file", &mut rust_abi_file, value)?;
            }
            _ => {
                if let Some(dir_value) = arg_str.strip_prefix("--out-dir=") {
                    assign_path_flag("--out-dir", &mut out_dir, OsString::from(dir_value))?;
                } else if let Some(file_value) = arg_str.strip_prefix("--rust-abi-file=") {
                    assign_path_flag(
                        "--rust-abi-file",
                        &mut rust_abi_file,
                        OsString::from(file_value),
                    )?;
                } else {
                    return Err(format!("unrecognized argument `{arg_str}`"));
                }
            }
        }
    }

    match subcommand {
        Some(subcommand) => Ok(ParsedCli::Run {
            subcommand,
            out_dir,
            rust_abi_file,
        }),
        None => Err("missing subcommand (expected `codegen` or `check`)".to_string()),
    }
}

/// Resolves the symmetric 4-case `--out-dir`/`--rust-abi-file` CLI matrix (`design.md` §2.3.5).
fn resolve_targets(
    out_dir: Option<PathBuf>,
    rust_abi_file: Option<PathBuf>,
) -> Result<(PathBuf, Option<PathBuf>), XtaskError> {
    match (out_dir, rust_abi_file) {
        (None, None) => Ok((default_out_dir()?, Some(default_rust_abi_file()?))),
        (Some(custom_out), None) => Ok((custom_out, None)),
        (None, Some(custom_rust)) => Ok((default_out_dir()?, Some(custom_rust))),
        (Some(custom_out), Some(custom_rust)) => Ok((custom_out, Some(custom_rust))),
    }
}

/// Runs `xtask` CLI parsing, target resolution, and `codegen` or `check` execution.
fn main() -> ExitCode {
    let parsed_cli = match parse_args(std::env::args_os().skip(1)) {
        Ok(parsed) => parsed,
        Err(error_message) => {
            eprintln!("error: {error_message}\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };

    let (subcommand, out_dir_flag, rust_abi_flag) = match parsed_cli {
        ParsedCli::Help => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        ParsedCli::Run {
            subcommand,
            out_dir,
            rust_abi_file,
        } => (subcommand, out_dir, rust_abi_file),
    };

    let (target_dir, target_rust_abi) = match resolve_targets(out_dir_flag, rust_abi_flag) {
        Ok(targets) => targets,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::FAILURE;
        }
    };

    match subcommand {
        Subcommand::Codegen => match write_all_targets(&target_dir, target_rust_abi.as_deref()) {
            Ok((out_report, rust_report)) => {
                println!(
                    "Generated {} protocol-types files in {} (pruned {} stale entries).",
                    out_report.written_files.len(),
                    target_dir.display(),
                    out_report.pruned_entries.len(),
                );
                if let (Some(rust_path), Some(_)) = (&target_rust_abi, &rust_report) {
                    println!(
                        "Synced Rust PROTOCOL_ABI_VERSION in {}.",
                        rust_path.display()
                    );
                }
                println!("PROTOCOL_ABI_VERSION = {}", out_report.protocol_abi_version);
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("error: {error}");
                ExitCode::FAILURE
            }
        },
        Subcommand::Check => match check_all_targets(&target_dir, target_rust_abi.as_deref()) {
            Ok((out_report, rust_report)) => {
                let rust_clean = rust_report.as_ref().is_none_or(|report| report.is_clean());
                if out_report.is_clean() && rust_clean {
                    print!("{}", out_report.format_human_report(&target_dir));
                    if let (Some(rust_path), Some(report)) = (&target_rust_abi, &rust_report) {
                        print!("{}", report.format_human_report(rust_path));
                    }
                    ExitCode::SUCCESS
                } else {
                    if !out_report.is_clean() {
                        eprint!("{}", out_report.format_human_report(&target_dir));
                    }
                    if let (Some(rust_path), Some(report)) = (&target_rust_abi, &rust_report)
                        && !report.is_clean()
                    {
                        eprint!("{}", report.format_human_report(rust_path));
                    }
                    ExitCode::FAILURE
                }
            }
            Err(error) => {
                eprintln!("error: {error}");
                ExitCode::FAILURE
            }
        },
    }
}
