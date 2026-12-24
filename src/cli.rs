use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

use crate::model::ScanMode;

#[derive(Debug, Parser)]
#[command(
    name = "edm",
    version,
    about = "Zero-pollution documentation health & Git dependency anchor checker"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ModeArg {
    Auto,
    Source,
    Management,
}

impl ModeArg {
    pub fn into_option(self) -> Option<ScanMode> {
        match self {
            ModeArg::Auto => None,
            ModeArg::Source => Some(ScanMode::Source),
            ModeArg::Management => Some(ScanMode::Management),
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Scan a repository or management directory for doc health & anchor drift (read-only)
    Check {
        /// Target directory to scan (defaults to current directory)
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Scan mode: auto (management dir => management, else source), source, or management
        #[arg(long, value_enum, default_value_t = ModeArg::Auto)]
        mode: ModeArg,

        /// Treat warnings (such as anchor drift or dirty anchored files) as failures (exit code 1)
        #[arg(long)]
        strict: bool,

        /// Maximum link hop depth from root README.md (default: 1 in source mode; 0 = unlimited; management mode defaults to unlimited)
        #[arg(long, value_name = "N")]
        max_depth: Option<usize>,

        /// Output machine-readable JSON
        #[arg(long)]
        json: bool,

        /// Glob pattern(s) to exclude from scanning (repeatable)
        #[arg(long = "ignore", value_name = "GLOB")]
        ignore_patterns: Vec<String>,
    },

    /// Show git diff for all drifted or dirty dependency anchors
    Diff {
        /// Markdown file or directory to inspect (defaults to current directory)
        #[arg(default_value = ".")]
        target: PathBuf,

        /// Output machine-readable JSON
        #[arg(long)]
        json: bool,

        /// Glob pattern(s) to exclude when scanning a directory (repeatable)
        #[arg(long = "ignore", value_name = "GLOB")]
        ignore_patterns: Vec<String>,
    },

    /// Refresh stale dependency anchors in-place to each file's latest git commit
    Sync {
        /// Markdown file or directory to sync (defaults to current directory)
        #[arg(default_value = ".")]
        target: PathBuf,

        /// Preview changes without writing any files
        #[arg(long)]
        dry_run: bool,

        /// Output machine-readable JSON
        #[arg(long)]
        json: bool,

        /// Glob pattern(s) to exclude when scanning a directory (repeatable)
        #[arg(long = "ignore", value_name = "GLOB")]
        ignore_patterns: Vec<String>,
    },

    /// Pin or update dependency anchor(s) for one or more files in a markdown document
    Pin {
        /// Target markdown document to annotate
        doc: PathBuf,

        /// Source/config file(s) to pin as dependencies
        #[arg(required = true)]
        files: Vec<PathBuf>,

        /// Preview changes without writing the document
        #[arg(long)]
        dry_run: bool,

        /// Output machine-readable JSON
        #[arg(long)]
        json: bool,
    },

    /// Print a structured documentation map of a repository (3 detail levels)
    Tree {
        /// Target directory to scan (defaults to current directory)
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Detail level: 1 = skeleton, 2 = catalog (default), 3 = full outline + anchor details
        #[arg(short = 'L', long, default_value_t = 2, value_parser = clap::value_parser!(u8).range(1..=3))]
        level: u8,

        /// Organize tree by markdown link references instead of physical folder layout
        #[arg(long)]
        by_links: bool,

        /// Scan mode: auto (management dir => management, else source), source, or management
        #[arg(long, value_enum, default_value_t = ModeArg::Auto)]
        mode: ModeArg,

        /// Output machine-readable JSON
        #[arg(long)]
        json: bool,

        /// Glob pattern(s) to exclude from scanning (repeatable)
        #[arg(long = "ignore", value_name = "GLOB")]
        ignore_patterns: Vec<String>,
    },

    /// Print embedded documentation guides (list | usage | anchors | all)
    Guide {
        /// Guide topic to display (omit or 'list' for catalog; 'usage', 'anchors', 'all')
        topic: Option<String>,

        /// Output machine-readable JSON
        #[arg(long)]
        json: bool,
    },
}
