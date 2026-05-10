//! `clonecode config` — interactive editor for ~/.config/clonecode/config.json.

use crate::config::{Config, DEFAULT_LAUNCHER, RepoConfig};
use crate::path_complete::DirPathCompleter;
use anyhow::Result;
use inquire::{Confirm, Select, Text};

pub fn run() -> Result<()> {
    let mut cfg = Config::load()?;
    loop {
        let pick = Select::new(
            "What would you like to edit?",
            vec!["Global defaults", "Per-repo settings", "Save & exit", "Discard & exit"],
        )
        .prompt()?;

        match pick {
            "Global defaults" => edit_globals(&mut cfg)?,
            "Per-repo settings" => edit_repo(&mut cfg)?,
            "Save & exit" => {
                cfg.save()?;
                println!("Saved.");
                return Ok(());
            }
            "Discard & exit" => {
                println!("Discarded.");
                return Ok(());
            }
            _ => unreachable!(),
        }
    }
}

fn edit_globals(cfg: &mut Config) -> Result<()> {
    let cur_target = cfg.default_target_dir.clone().unwrap_or_default();
    let new_target = Text::new("Default target dir:")
        .with_initial_value(&cur_target)
        .with_autocomplete(DirPathCompleter)
        .with_help_message("Used as the prompt default for new repos. Leave empty to disable.")
        .prompt()?;
    cfg.default_target_dir = if new_target.trim().is_empty() {
        None
    } else {
        Some(new_target.trim().to_string())
    };

    let cur_launcher = cfg.default_launcher.clone().unwrap_or(DEFAULT_LAUNCHER.into());
    let new_launcher = Text::new("Default launcher:")
        .with_initial_value(&cur_launcher)
        .with_help_message("Command exec'd in each new clone. Falls back to `claude`.")
        .prompt()?;
    cfg.default_launcher = if new_launcher.trim().is_empty() {
        None
    } else {
        Some(new_launcher.trim().to_string())
    };
    Ok(())
}

fn edit_repo(cfg: &mut Config) -> Result<()> {
    let mut keys: Vec<String> = cfg.repos.keys().cloned().collect();
    if keys.is_empty() {
        println!("No repos configured yet. Run `clonecode` inside a repo first.");
        return Ok(());
    }
    keys.sort();
    let pick = Select::new("Which repo?", keys).prompt()?;
    let entry = cfg.repos.entry(pick.clone()).or_default();

    let cur_target = entry.target_dir.clone().unwrap_or_default();
    let new_target = Text::new("targetDir:")
        .with_initial_value(&cur_target)
        .with_autocomplete(DirPathCompleter)
        .prompt()?;
    entry.target_dir = if new_target.trim().is_empty() {
        None
    } else {
        Some(new_target.trim().to_string())
    };

    let cur_post = entry.post_clone.clone().unwrap_or_default();
    let new_post = Text::new("postClone (shell command):")
        .with_initial_value(&cur_post)
        .with_help_message("Run after clone in the new clone's directory. Empty = none.")
        .prompt()?;
    entry.post_clone = if new_post.trim().is_empty() {
        None
    } else {
        Some(new_post.trim().to_string())
    };

    entry.recurse_submodules = Confirm::new("Recurse submodules?")
        .with_default(entry.recurse_submodules)
        .prompt()?;

    let cur_allow = entry.untracked_allowlist.join(",");
    let new_allow = Text::new("Untracked allowlist (comma-separated globs):")
        .with_initial_value(&cur_allow)
        .with_help_message("e.g., `.env,.env.local,config/local.yml`")
        .prompt()?;
    entry.untracked_allowlist = new_allow
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    let cur_launcher = entry.launcher.clone().unwrap_or_default();
    let new_launcher = Text::new("Launcher (override; empty = use default):")
        .with_initial_value(&cur_launcher)
        .prompt()?;
    entry.launcher = if new_launcher.trim().is_empty() {
        None
    } else {
        Some(new_launcher.trim().to_string())
    };

    let _ = RepoConfig::default(); // pacify unused warning if we ever drop fields
    Ok(())
}
