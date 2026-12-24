use std::process::ExitCode;

use clap::Parser;

use eucli_doc_manager::anchor;
use eucli_doc_manager::cli::{Cli, Commands};
use eucli_doc_manager::error::Result;
use eucli_doc_manager::guide;
use eucli_doc_manager::output;
use eucli_doc_manager::rules::{run_check, CheckOptions};
use eucli_doc_manager::tree::{build_tree, TreeOptions};

fn main() -> ExitCode {
    let cli = Cli::parse();
    match dispatch(cli) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("[edm] error: {err}");
            ExitCode::from(2)
        }
    }
}

fn dispatch(cli: Cli) -> Result<ExitCode> {
    match cli.command {
        Commands::Check {
            path,
            mode,
            strict,
            max_depth,
            json,
            ignore_patterns,
        } => {
            let report = run_check(&CheckOptions {
                root: path,
                mode: mode.into_option(),
                strict,
                max_depth,
                ignore_patterns,
            })?;
            output::print_check_report(&report, json);
            if report.passed {
                Ok(ExitCode::SUCCESS)
            } else {
                Ok(ExitCode::from(1))
            }
        }
        Commands::Diff {
            target,
            json,
            ignore_patterns,
        } => {
            let entries = anchor::collect_anchor_diffs(&target, &ignore_patterns)?;
            output::print_diff_entries(&entries, json);
            Ok(ExitCode::SUCCESS)
        }
        Commands::Sync {
            target,
            dry_run,
            json,
            ignore_patterns,
        } => {
            let changes = anchor::sync_anchors(&target, &ignore_patterns, dry_run)?;
            output::print_sync_changes(&changes, dry_run, json);
            Ok(ExitCode::SUCCESS)
        }
        Commands::Pin {
            doc,
            files,
            dry_run,
            json,
        } => {
            let changes = anchor::pin_files(&doc, &files, dry_run)?;
            output::print_pin_changes(&changes, dry_run, json);
            Ok(ExitCode::SUCCESS)
        }
        Commands::Tree {
            path,
            level,
            by_links,
            mode,
            json,
            ignore_patterns,
        } => {
            let report = build_tree(&TreeOptions {
                root: path,
                mode: mode.into_option(),
                level,
                by_links,
                resolve_anchors: level >= 2 || json,
                ignore_patterns,
            })?;
            output::print_tree_report(&report, json);
            Ok(ExitCode::SUCCESS)
        }
        Commands::Guide { topic, json } => {
            let rendered = guide::render_guide(topic.as_deref(), json)?;
            print!("{rendered}");
            if !rendered.ends_with('\n') {
                println!();
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}
