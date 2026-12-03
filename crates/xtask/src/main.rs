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
        cmd: Subcommand,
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
            into <out-dir> (default: packages/protocol-types/generated) and prune
            stale files inside <out-dir>/schemas and <out-dir>/ts.
  check     Generate outputs in memory and verify exact file-set and byte-for-byte
            parity against <out-dir>, exiting 1 on any drift.

Options:
  --out-dir <DIR>   Override target output directory (defaults to
                    <workspace_root>/packages/protocol-types/generated).
  -h, --help        Print this help message.
";

fn parse_args<I>(args: I) -> Result<ParsedCli, String>
where
    I: IntoIterator<Item = OsString>,
{
    let mut iter = args.into_iter();
    let mut cmd: Option<Subcommand> = None;
    let mut out_dir: Option<PathBuf> = None;

    while let Some(arg) = iter.next() {
        if let Some(s) = arg.to_str() {
            match s {
                "-h" | "--help" => return Ok(ParsedCli::Help),
                "codegen" => {
                    if cmd.is_some() {
                        return Err("unexpected extra subcommand `codegen`".to_string());
                    }
                    cmd = Some(Subcommand::Codegen);
                    continue;
                }
                "check" => {
                    if cmd.is_some() {
                        return Err("unexpected extra subcommand `check`".to_string());
                    }
                    cmd = Some(Subcommand::Check);
                    continue;
                }
                "--out-dir" => {
                    if out_dir.is_some() {
                        return Err("duplicate `--out-dir` flag".to_string());
                    }
                    let val = iter
                        .next()
                        .ok_or_else(|| "missing directory path after `--out-dir`".to_string())?;
                    if val.is_empty() {
                        return Err("`--out-dir` path must not be empty".to_string());
                    }
                    out_dir = Some(PathBuf::from(val));
                    continue;
                }
                _ => {
                    if let Some(rest) = s.strip_prefix("--out-dir=") {
                        if out_dir.is_some() {
                            return Err("duplicate `--out-dir` flag".to_string());
                        }
                        if rest.is_empty() {
                            return Err("`--out-dir` path must not be empty".to_string());
                        }
                        out_dir = Some(PathBuf::from(rest));
                        continue;
                    }
                    return Err(format!("unrecognized argument `{s}`"));
                }
            }
        } else {
            return Err("unrecognized non-UTF-8 argument".to_string());
        }
    }

    match cmd {
        Some(cmd) => Ok(ParsedCli::Run { cmd, out_dir }),
        None => Err("missing subcommand (expected `codegen` or `check`)".to_string()),
    }
}

fn main() -> ExitCode {
    let parsed = match parse_args(std::env::args_os().skip(1)) {
        Ok(parsed) => parsed,
        Err(msg) => {
            eprintln!("error: {msg}\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };

    let (cmd, out_dir) = match parsed {
        ParsedCli::Help => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        ParsedCli::Run { cmd, out_dir } => (cmd, out_dir),
    };

    let target_dir = match out_dir {
        Some(dir) => dir,
        None => match default_out_dir() {
            Ok(dir) => dir,
            Err(err) => {
                eprintln!("error: {err}");
                return ExitCode::FAILURE;
            }
        },
    };

    match cmd {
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
            Err(err) => {
                eprintln!("error: {err}");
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
            Err(err) => {
                eprintln!("error: {err}");
                ExitCode::FAILURE
            }
        },
    }
}
