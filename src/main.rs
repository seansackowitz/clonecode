//! clonecode — spin up isolated clones of a git repo and launch a tool in them.
//!
//! See README.md for usage.

mod cli;
mod clone;
mod config;
mod launcher;
mod path_complete;
mod repo;
mod subcommands;
mod util;
mod wordlist;

use anyhow::Result;
use clap::{CommandFactory, Parser};

fn main() -> Result<()> {
    // Dynamic shell completion: when invoked with `COMPLETE=<shell>` set, this
    // emits either the shell-side registration shim (no further args) or the
    // completion candidates for the current Tab — and exits before clap parses.
    // Must run before any other stdout writes.
    clap_complete::CompleteEnv::with_factory(cli::Cli::command).complete();

    let args = cli::Cli::parse();
    match args.command {
        Some(cli::Command::List(opts)) => subcommands::list::run(opts),
        Some(cli::Command::Rm(opts)) => subcommands::rm::run(opts),
        Some(cli::Command::Cd(opts)) => subcommands::cd::run(opts),
        Some(cli::Command::Config) => subcommands::config_cmd::run(),
        Some(cli::Command::Setup) => subcommands::setup::run(),
        None => clone::run(args.clone_args),
    }
}
