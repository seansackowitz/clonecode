//! clap-based CLI definitions.

use clap::{Args, Parser, Subcommand};
use clap_complete::ArgValueCompleter;

#[derive(Parser, Debug)]
#[command(
    name = "clonecode",
    version,
    about = "Spin up isolated clones of a git repo and launch Claude Code (or any tool) in them.",
    arg_required_else_help = false
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,

    #[command(flatten)]
    pub clone_args: CloneArgs,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// List clones for the current repo (or all repos with --all).
    List(ListArgs),
    /// Delete a clone. Refuses dirty/unpushed clones unless --force.
    Rm(RmArgs),
    /// Reattach: chdir into an existing clone and launch the launcher.
    Cd(CdArgs),
    /// Edit ~/.config/clonecode/config.json interactively.
    Config,
    /// First-run wizard: set global defaults and (optionally) install shell tab completion.
    Setup,
}

/// Default invocation: clone + launch.
#[derive(Args, Debug, Default)]
pub struct CloneArgs {
    /// Name for the new clone directory. If omitted, a random `<adj>-<noun>` is used.
    pub name: Option<String>,

    /// Branch to check out (creates new off default if it doesn't exist on remote).
    /// If `name` is omitted, also used as the directory name.
    #[arg(short = 'b', long = "branch")]
    pub branch: Option<String>,

    /// Remote to clone from when `origin` is missing and multiple remotes exist.
    #[arg(long)]
    pub remote: Option<String>,

    /// Override the launcher command for this invocation (default from config).
    /// May include args, e.g. `--launcher "claude --resume"`.
    #[arg(long)]
    pub launcher: Option<String>,

    /// Extra args appended to the launcher, after `--`.
    /// e.g. `clonecode my-clone -- --resume abc123`.
    #[arg(last = true)]
    pub launcher_args: Vec<String>,
}

#[derive(Args, Debug)]
pub struct ListArgs {
    /// List clones for every configured repo, not just the current one.
    #[arg(long)]
    pub all: bool,
}

#[derive(Args, Debug)]
pub struct RmArgs {
    /// Name of the clone to delete.
    #[arg(add = ArgValueCompleter::new(crate::subcommands::list::complete_clone_names))]
    pub name: String,

    /// Skip dirty/unpushed-state safety check.
    #[arg(short = 'f', long)]
    pub force: bool,
}

#[derive(Args, Debug)]
pub struct CdArgs {
    /// Name of the clone to attach to.
    #[arg(add = ArgValueCompleter::new(crate::subcommands::list::complete_clone_names))]
    pub name: String,

    /// Override the launcher command (default from config).
    /// May include args, e.g. `--launcher "claude --resume"`.
    #[arg(long)]
    pub launcher: Option<String>,

    /// Extra args appended to the launcher, after `--`.
    /// e.g. `clonecode cd my-clone -- --resume abc123`.
    #[arg(last = true)]
    pub launcher_args: Vec<String>,
}
