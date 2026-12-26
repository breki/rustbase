// The `#[cfg(feature)]` groups are the optional command groups
// declared in `Cargo.toml`.
#[cfg(feature = "template-tools")]
mod backfeed;
#[cfg(feature = "deploy")]
mod deploy;
#[cfg(feature = "deploy")]
mod deploy_config;
#[cfg(feature = "deploy")]
mod deploy_guard;
#[cfg(feature = "deploy")]
mod deploy_remote;
#[cfg(feature = "deploy")]
mod deploy_setup;
mod helpers;
#[cfg(feature = "template-tools")]
mod sync_review;
mod validate;

use clap::{Parser, Subcommand};
use rustbase_xtask::cli::{self, LibCommand};

use helpers::tasks_config;

// No description: clap would otherwise print the doc comment of a
// command enum, the library's included, as one.
#[derive(Parser)]
#[command(name = "xtask", about = None, long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: XCommand,
}

/// The library's subcommands, then this project's own.
#[derive(Subcommand)]
enum XCommand {
    #[command(flatten)]
    Lib(LibCommand),
    /// Run every gate in order (CLAUDE.md, Definition of Done)
    Validate {
        /// Check formatting read-only (`fmt --check`)
        /// instead of auto-fixing it in place. Use in CI
        /// or before partial staging.
        #[arg(long)]
        check: bool,
        /// Leave a gate out of this run, by its subcommand
        /// (`coverage`, `dupes`, `test` for the xtask tests)
        /// or its name; repeatable. An unknown name is refused
        /// with the list
        #[arg(long, value_name = "GATE")]
        skip: Vec<String>,
    },
    /// Deploy to a remote Linux host (build frontend, sync,
    /// build on remote, restart service)
    #[cfg(feature = "deploy")]
    Deploy,
    /// One-time remote provisioning (user, dirs, service)
    #[cfg(feature = "deploy")]
    DeploySetup,
    /// Inspect committed changes in both directions without advancing markers
    #[cfg(feature = "template-tools")]
    SyncReview {
        /// Downstream repository root
        downstream_path: String,
        /// Ledger key for a checkout whose directory differs from the project
        #[arg(long)]
        name: Option<String>,
        /// Explicit downstream baseline when the ledger has no usable commit
        #[arg(long)]
        downstream_base: Option<String>,
    },
    /// Print a downstream's template-feedback entries on or
    /// after its backfeed-ledger watermark (the `/template-
    /// backfeed` delta; requires the downstream path)
    #[cfg(feature = "template-tools")]
    BackfeedDiff {
        /// Path to the downstream rustbase-derived project
        downstream_path: String,
        /// Ledger key for this downstream (default: the final
        /// path component). Use for worktree layouts like
        /// `../ledgerstone/main` whose basename is a branch.
        #[arg(long)]
        name: Option<String>,
    },
    /// Advance the backfeed-ledger watermark for a downstream
    /// after evaluating a batch of its feedback
    #[cfg(feature = "template-tools")]
    BackfeedRecord {
        /// Path to the downstream rustbase-derived project
        downstream_path: String,
        /// Newest feedback-entry date evaluated (`YYYY-MM-DD`)
        #[arg(long)]
        watermark: String,
        /// Downstream commit SHA (default: read from its `.git`)
        #[arg(long)]
        head: Option<String>,
        /// Ledger key for this downstream (default: the final
        /// path component). Use for worktree layouts like
        /// `../ledgerstone/main` whose basename is a branch.
        #[arg(long)]
        name: Option<String>,
    },
}

fn main() {
    let cli = Cli::parse();

    let result = match cli.command {
        XCommand::Lib(cmd) => cli::run(cmd, &tasks_config()),
        XCommand::Validate { check, skip } => validate::validate(check, &skip),
        #[cfg(feature = "deploy")]
        XCommand::Deploy => deploy::deploy(),
        #[cfg(feature = "deploy")]
        XCommand::DeploySetup => deploy_setup::deploy_setup(),
        #[cfg(feature = "template-tools")]
        XCommand::SyncReview {
            downstream_path,
            name,
            downstream_base,
        } => sync_review::run(
            &downstream_path,
            name.as_deref(),
            downstream_base.as_deref(),
        ),
        #[cfg(feature = "template-tools")]
        XCommand::BackfeedDiff {
            downstream_path,
            name,
        } => backfeed::backfeed_diff(&downstream_path, name.as_deref()),
        #[cfg(feature = "template-tools")]
        XCommand::BackfeedRecord {
            downstream_path,
            watermark,
            head,
            name,
        } => backfeed::backfeed_record(
            &downstream_path,
            &watermark,
            head.as_deref(),
            name.as_deref(),
        ),
    };

    if let Err(e) = result {
        eprintln!("{}", error_line(&e));
        std::process::exit(1);
    }
}

/// The line a failed command ends with, which `validate` also writes
/// to its log.
fn error_line(e: &str) -> String {
    format!("xtask error: {e}")
}
