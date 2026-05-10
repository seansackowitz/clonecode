//! `clonecode cd <name>` — chdir + execvp into an existing clone.

use crate::cli::CdArgs;
use crate::config::{Config, expand_path};
use crate::launcher::exec_launcher;
use crate::repo;
use anyhow::{Context, Result, bail};

pub fn run(args: CdArgs) -> Result<()> {
    let cfg = Config::load()?;
    let cwd = std::env::current_dir().context("getting cwd")?;
    let source = repo::discover(&cwd, None)
        .context("`clonecode cd` must be run from inside the source repo")?;

    let target_dir = cfg
        .repos
        .get(&source.repo_key)
        .and_then(|r| r.target_dir.as_deref())
        .ok_or_else(|| anyhow::anyhow!("no targetDir configured for this repo"))?;
    let clone_path = expand_path(target_dir)?.join(&source.name).join(&args.name);

    if !clone_path.exists() {
        bail!("no such clone: {}", clone_path.display());
    }

    let launcher = args
        .launcher
        .as_deref()
        .unwrap_or_else(|| cfg.launcher_for(&source.repo_key));
    exec_launcher(&clone_path, launcher, &args.launcher_args)?;
    unreachable!();
}
