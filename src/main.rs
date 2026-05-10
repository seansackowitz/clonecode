//! clonecode — spin up isolated clones of a git repo and launch a tool in them.
//!
//! See README.md for usage.

mod cli;
mod clone;
mod config;
mod launcher;
mod repo;
mod subcommands;
mod util;
mod wordlist;

use anyhow::Result;
use clap::Parser;

fn main() -> Result<()> {
    let args = cli::Cli::parse();
    match args.command {
        Some(cli::Command::List(opts)) => subcommands::list::run(opts),
        Some(cli::Command::Rm(opts)) => subcommands::rm::run(opts),
        Some(cli::Command::Cd(opts)) => subcommands::cd::run(opts),
        Some(cli::Command::Config) => subcommands::config_cmd::run(),
        None => clone::run(args.clone_args),
    }
}
