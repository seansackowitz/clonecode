//! `clonecode rm <name>` — delete a clone, refusing dirty/unpushed without --force.

use crate::cli::RmArgs;
use crate::config::{Config, expand_path};
use crate::repo;
use anyhow::{Context, Result, bail};
use std::fs;
use std::path::PathBuf;

pub fn run(args: RmArgs) -> Result<()> {
    let cfg = Config::load()?;
    let cwd = std::env::current_dir().context("getting cwd")?;
    let source = repo::discover(&cwd, None)
        .context("`clonecode rm` must be run from inside the source repo")?;

    let target_parent = cfg
        .repos
        .get(&source.repo_key)
        .and_then(|r| r.target_dir.as_deref())
        .map(expand_path)
        .transpose()?
        .map(|p| p.join(&source.name))
        .ok_or_else(|| anyhow::anyhow!("no targetDir configured for this repo"))?;

    let clone_path: PathBuf = target_parent.join(&args.name);
    if !clone_path.exists() {
        bail!("no such clone: {}", clone_path.display());
    }

    if !args.force {
        let dirty = repo::is_dirty(&clone_path).unwrap_or(false);
        let unpushed = repo::has_unpushed(&clone_path).unwrap_or(false);
        if dirty || unpushed {
            let mut reasons = Vec::new();
            if dirty {
                reasons.push("uncommitted changes");
            }
            if unpushed {
                reasons.push("unpushed commits");
            }
            bail!(
                "{} has {}; rerun with --force to delete anyway",
                clone_path.display(),
                reasons.join(" and ")
            );
        }
    }

    fs::remove_dir_all(&clone_path)
        .with_context(|| format!("removing {}", clone_path.display()))?;
    println!("removed {}", clone_path.display());
    Ok(())
}
