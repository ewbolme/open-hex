//! CLI entry point for workspace `protocol-types` codegen and drift verification.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use xtask::{check_generated, default_out_dir, write_generated};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Subcommand {
    Codegen,
    Check,
}

#[derive(Debug, PartialEq, Eq)]
enum ParsedCli {
    Run {
        subcommand: Subcommand,
        out_dir: Option<PathBuf>,
    },
    Help,
}

const USAGE: &str = "\
Usage:
  cargo run -p xtask -- codegen [--out-dir <DIR>]
  cargo run -p xtask -- check [--out-dir <DIR>]

Commands:
  codegen   Generate JSON Schema, TypeScript DTOs, protocol_abi.ts, and index.ts
            into <DIR> (default: packages/protocol-types/generated).
            WARNING: `codegen --out-dir <DIR>` takes exclusive ownership of
            <DIR>/schemas and <DIR>/ts and prunes any unrecognized files or
            subdirectories inside those two folders.
  check     Generate outputs in memory and verify exact file-set and byte-for-byte
            parity against <DIR>, exiting 1 on any drift.

Options:
  --out-dir <DIR>   Override target output directory (defaults to
                    <workspace_root>/packages/protocol-types/generated).
  -h, --help        Print this help message.
";

/// Parses CLI arguments after argv[0] into a [`ParsedCli`] command or a usage error message.
fn parse_args<I>(args: I) -> Result<ParsedCli, String>
where
    I: IntoIterator<Item = OsString>,
{
    let mut arg_iter = args.into_iter();
    let mut subcommand: Option<Subcommand> = None;
    let mut out_dir: Option<PathBuf> = None;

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
                if out_dir.is_some() {
                    return Err("duplicate `--out-dir` flag".to_string());
                }
                let dir_value = arg_iter
                    .next()
                    .ok_or_else(|| "missing directory path after `--out-dir`".to_string())?;
                if dir_value.is_empty() {
                    return Err("`--out-dir` path must not be empty".to_string());
                }
                out_dir = Some(PathBuf::from(dir_value));
            }
            _ => {
                if let Some(dir_value) = arg_str.strip_prefix("--out-dir=") {
                    if out_dir.is_some() {
                        return Err("duplicate `--out-dir` flag".to_string());
                    }
                    if dir_value.is_empty() {
                        return Err("`--out-dir` path must not be empty".to_string());
                    }
                    out_dir = Some(PathBuf::from(dir_value));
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
        }),
        None => Err("missing subcommand (expected `codegen` or `check`)".to_string()),
    }
}

fn main() -> ExitCode {
    let parsed_cli = match parse_args(std::env::args_os().skip(1)) {
        Ok(parsed) => parsed,
        Err(error_message) => {
            eprintln!("error: {error_message}\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };

    let (subcommand, out_dir) = match parsed_cli {
        ParsedCli::Help => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        ParsedCli::Run {
            subcommand,
            out_dir,
        } => (subcommand, out_dir),
    };

    let target_dir = match out_dir {
        Some(dir_path) => dir_path,
        None => match default_out_dir() {
            Ok(dir_path) => dir_path,
            Err(error) => {
                eprintln!("error: {error}");
                return ExitCode::FAILURE;
            }
        },
    };

    match subcommand {
        Subcommand::Codegen => match write_generated(&target_dir) {
            Ok(report) => {
                println!(
                    "Generated {} protocol-types files in {} (pruned {} stale entries).",
                    report.written_files.len(),
                    target_dir.display(),
                    report.pruned_entries.len(),
                );
                println!("PROTOCOL_ABI_VERSION = {}", report.protocol_abi_version);
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("error: {error}");
                ExitCode::FAILURE
            }
        },
        Subcommand::Check => match check_generated(&target_dir) {
            Ok(report) => {
                if report.is_clean() {
                    print!("{}", report.format_human_report(&target_dir));
                    ExitCode::SUCCESS
                } else {
                    eprint!("{}", report.format_human_report(&target_dir));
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
