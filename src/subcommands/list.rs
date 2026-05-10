//! `clonecode list` — list clones for the current repo (or all repos with --all).

use crate::cli::ListArgs;
use crate::config::{Config, expand_path};
use crate::repo;
use anyhow::{Context, Result};
use clap_complete::CompletionCandidate;
use std::ffi::OsStr;
use std::fs;
use std::path::Path;

pub fn run(args: ListArgs) -> Result<()> {
    let cfg = Config::load()?;
    if args.all {
        list_all(&cfg)
    } else {
        list_current(&cfg)
    }
}

fn list_current(cfg: &Config) -> Result<()> {
    let cwd = std::env::current_dir().context("getting cwd")?;
    let source = repo::discover(&cwd, None);
    let source = match source {
        Ok(s) => s,
        Err(e) => {
            eprintln!("note: {e}. Use `clonecode list --all` to see every repo.");
            return Ok(());
        }
    };
    let Some(rc) = cfg.repos.get(&source.repo_key) else {
        println!("No clones recorded for `{}`.", source.name);
        return Ok(());
    };
    let Some(target) = rc.target_dir.as_deref() else {
        println!("No targetDir configured for `{}`.", source.name);
        return Ok(());
    };
    let dir = expand_path(target)?.join(&source.name);
    print_clones(&source.name, &dir);
    Ok(())
}

/// Names of clones for the repo at cwd. Returns empty on any error (no config,
/// not in a repo, missing targetDir, unreadable dir) — used by tab completion,
/// which must never fail.
pub fn clone_names_for_current_repo() -> Vec<String> {
    let cfg = match Config::load() {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };
    let cwd = match std::env::current_dir() {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };
    let source = match repo::discover(&cwd, None) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let Some(rc) = cfg.repos.get(&source.repo_key) else {
        return Vec::new();
    };
    let Some(target) = rc.target_dir.as_deref() else {
        return Vec::new();
    };
    let dir = match expand_path(target) {
        Ok(d) => d.join(&source.name),
        Err(_) => return Vec::new(),
    };
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// `ArgValueCompleter` callback for `clonecode rm <name>` and `clonecode cd <name>`.
pub fn complete_clone_names(current: &OsStr) -> Vec<CompletionCandidate> {
    let prefix = current.to_string_lossy();
    clone_names_for_current_repo()
        .into_iter()
        .filter(|n| n.starts_with(prefix.as_ref()))
        .map(CompletionCandidate::new)
        .collect()
}

fn list_all(cfg: &Config) -> Result<()> {
    if cfg.repos.is_empty() {
        println!("No repos configured yet.");
        return Ok(());
    }
    for (key, rc) in &cfg.repos {
        let Some(target) = rc.target_dir.as_deref() else {
            continue;
        };
        let name = repo_name_for_key(key);
        let dir = expand_path(target)?.join(&name);
        print_clones(&name, &dir);
        println!();
    }
    Ok(())
}

fn repo_name_for_key(key: &str) -> String {
    if let Some(rest) = key.strip_prefix("local:") {
        Path::new(rest)
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "repo".to_string())
    } else {
        crate::repo::repo_name_from_url(key)
    }
}

fn print_clones(repo_name: &str, dir: &Path) {
    println!("{repo_name}  ({})", dir.display());
    if !dir.exists() {
        println!("  (no clones)");
        return;
    }
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) => {
            println!("  error reading dir: {e}");
            return;
        }
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    if names.is_empty() {
        println!("  (no clones)");
    } else {
        for n in names {
            println!("  {n}");
        }
    }
}
