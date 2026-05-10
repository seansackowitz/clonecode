//! Config loading and persistence.
//!
//! Lives at `~/.config/clonecode/config.json`. Per-repo entries are keyed by
//! the normalized remote URL of the source repo (see `repo::repo_key`).
//!
//! All fields are optional; missing values fall back to global defaults, then
//! to hard-coded defaults (e.g., launcher = "claude").

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_LAUNCHER: &str = "claude";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    /// Pre-fills first-run prompt for repos without a `targetDir`.
    pub default_target_dir: Option<String>,

    /// Default launcher command (defaults to `"claude"` if unset).
    pub default_launcher: Option<String>,

    /// Per-repo entries, keyed by normalized remote URL (or `local:<abs-path>`).
    pub repos: BTreeMap<String, RepoConfig>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RepoConfig {
    /// Parent directory under which `<repo-name>/<clone-name>/` is created.
    /// May contain `~`; expanded on use.
    pub target_dir: Option<String>,

    /// Shell command run in the clone after git clone + LFS + allowlist copy.
    pub post_clone: Option<String>,

    /// Pass `--recurse-submodules` to `git clone`.
    #[serde(default)]
    pub recurse_submodules: bool,

    /// Glob patterns of untracked/ignored files to copy from source repo into clone.
    #[serde(default)]
    pub untracked_allowlist: Vec<String>,

    /// Per-repo override of the launcher command.
    pub launcher: Option<String>,
}

impl Config {
    /// Load config from the standard path, returning a default empty config if absent.
    pub fn load() -> Result<Self> {
        let path = config_path()?;
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = fs::read_to_string(&path)
            .with_context(|| format!("reading config at {}", path.display()))?;
        if text.trim().is_empty() {
            return Ok(Self::default());
        }
        let cfg: Self = serde_json::from_str(&text)
            .with_context(|| format!("parsing config at {}", path.display()))?;
        Ok(cfg)
    }

    /// Persist config atomically (write to temp + rename).
    pub fn save(&self) -> Result<()> {
        let path = config_path()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("creating config dir {}", parent.display()))?;
        }
        let text = serde_json::to_string_pretty(self)?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, text).with_context(|| format!("writing {}", tmp.display()))?;
        fs::rename(&tmp, &path)
            .with_context(|| format!("renaming into place {}", path.display()))?;
        Ok(())
    }

    pub fn launcher_for<'a>(&'a self, repo_key: &str) -> &'a str {
        self.repos
            .get(repo_key)
            .and_then(|r| r.launcher.as_deref())
            .or(self.default_launcher.as_deref())
            .unwrap_or(DEFAULT_LAUNCHER)
    }
}

/// Returns `~/.config/clonecode/config.json` (XDG-style, but we honor only
/// `XDG_CONFIG_HOME` if set; otherwise `~/.config`).
pub fn config_path() -> Result<PathBuf> {
    let base = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => dirs::home_dir()
            .context("could not determine home directory")?
            .join(".config"),
    };
    Ok(base.join("clonecode").join("config.json"))
}

/// Expand a `~`-prefixed string to an absolute path.
pub fn expand_path(p: &str) -> Result<PathBuf> {
    let s = shellexpand::tilde(p);
    let path = Path::new(s.as_ref());
    Ok(path.to_path_buf())
}
