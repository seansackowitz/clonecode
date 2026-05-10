//! Source repo discovery and remote resolution.
//!
//! All git operations shell out to the `git` binary so credential helpers,
//! LFS, submodules, and config inheritance "just work" without our involvement.

use crate::util::run_capture;
use anyhow::{Context, Result, anyhow, bail};
use std::path::{Path, PathBuf};

/// What we discovered about the source repo at the current cwd.
#[derive(Debug, Clone)]
pub struct SourceRepo {
    /// Toplevel of the source working tree.
    pub root: PathBuf,
    /// Repo name derived from the source URL or local path.
    pub name: String,
    /// Source we'll pass to `git clone` (URL or local path).
    pub clone_source: CloneSource,
    /// Stable identifier used as the config map key.
    pub repo_key: String,
}

#[derive(Debug, Clone)]
pub enum CloneSource {
    /// Clone from a remote URL. The string is what we'll pass to `git clone`.
    Remote { name: String, url: String },
    /// No remotes at all — fall back to cloning the local source dir.
    Local { path: PathBuf },
}

/// Discover the source repo containing `cwd`, picking a remote per the
/// precedence rules:
///
/// 1. `origin` exists → use it.
/// 2. Exactly one non-origin remote → use it.
/// 3. Multiple non-origin remotes → use `preferred` if given, else error
///    (caller should prompt and retry).
/// 4. Zero remotes → local clone of the source dir.
pub fn discover(cwd: &Path, preferred: Option<&str>) -> Result<SourceRepo> {
    let root = git_toplevel(cwd)?;
    let remotes = list_remotes(&root)?;

    let clone_source = if remotes.iter().any(|r| r == "origin") {
        let url = remote_url(&root, "origin")?;
        CloneSource::Remote {
            name: "origin".to_string(),
            url,
        }
    } else if remotes.is_empty() {
        CloneSource::Local { path: root.clone() }
    } else if let Some(pref) = preferred {
        if !remotes.iter().any(|r| r == pref) {
            bail!(
                "remote `{pref}` not found. Available: {}",
                remotes.join(", ")
            );
        }
        let url = remote_url(&root, pref)?;
        CloneSource::Remote {
            name: pref.to_string(),
            url,
        }
    } else if remotes.len() == 1 {
        let only = &remotes[0];
        let url = remote_url(&root, only)?;
        CloneSource::Remote {
            name: only.clone(),
            url,
        }
    } else {
        return Err(MultipleRemotes(remotes).into());
    };

    let name = repo_name_from_source(&clone_source);
    let repo_key = repo_key_from_source(&clone_source);

    Ok(SourceRepo {
        root,
        name,
        clone_source,
        repo_key,
    })
}

/// Sentinel error used by `discover` so the caller can prompt for which remote.
#[derive(Debug)]
pub struct MultipleRemotes(pub Vec<String>);

impl std::fmt::Display for MultipleRemotes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "multiple remotes (no `origin`): {}",
            self.0.join(", ")
        )
    }
}

impl std::error::Error for MultipleRemotes {}

pub fn git_toplevel(cwd: &Path) -> Result<PathBuf> {
    let out = run_capture("git", ["rev-parse", "--show-toplevel"], Some(cwd))
        .map_err(|_| anyhow!("not inside a git repository"))?;
    Ok(PathBuf::from(out))
}

pub fn list_remotes(root: &Path) -> Result<Vec<String>> {
    let out = run_capture("git", ["remote"], Some(root))?;
    Ok(out
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect())
}

pub fn remote_url(root: &Path, remote: &str) -> Result<String> {
    run_capture("git", ["remote", "get-url", remote], Some(root))
        .with_context(|| format!("getting URL for remote `{remote}`"))
}

/// Extract a repo name from the clone source. For URLs, strips a trailing
/// `.git` and takes the final path segment. For local paths, the directory
/// basename.
fn repo_name_from_source(src: &CloneSource) -> String {
    match src {
        CloneSource::Remote { url, .. } => repo_name_from_url(url),
        CloneSource::Local { path } => path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "repo".to_string()),
    }
}

/// `git@github.com:acme/foo.git` → `foo`; `https://x.com/a/b.git/` → `b`.
pub fn repo_name_from_url(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    let last_segment = trimmed
        .rsplit(|c| c == '/' || c == ':')
        .next()
        .unwrap_or(trimmed);
    last_segment
        .strip_suffix(".git")
        .unwrap_or(last_segment)
        .to_string()
}

/// Stable config key. URLs are normalized lightly (trim trailing `/` and
/// `.git`); local paths are prefixed with `local:` so they can't collide with
/// URL keys.
pub fn repo_key_from_source(src: &CloneSource) -> String {
    match src {
        CloneSource::Remote { url, .. } => normalize_url_key(url),
        CloneSource::Local { path } => format!("local:{}", path.display()),
    }
}

pub fn normalize_url_key(url: &str) -> String {
    url.trim()
        .trim_end_matches('/')
        .trim_end_matches(".git")
        .to_string()
}

/// True if the working tree at `root` has uncommitted changes.
pub fn is_dirty(root: &Path) -> Result<bool> {
    let out = run_capture("git", ["status", "--porcelain"], Some(root))?;
    Ok(!out.is_empty())
}

/// True if any local branch has commits not on its upstream (or has no upstream).
pub fn has_unpushed(root: &Path) -> Result<bool> {
    // `git for-each-ref` plus per-branch upstream check is robust across detached state.
    // We list local branches and their upstream tracking info.
    let out = run_capture(
        "git",
        [
            "for-each-ref",
            "--format=%(refname:short) %(upstream:short) %(upstream:track)",
            "refs/heads",
        ],
        Some(root),
    )?;
    for line in out.lines() {
        let mut parts = line.splitn(3, ' ');
        let _branch = parts.next().unwrap_or("");
        let upstream = parts.next().unwrap_or("");
        let track = parts.next().unwrap_or("");
        if upstream.is_empty() {
            // No upstream — treat as unpushed if there are commits on the branch.
            // (Simplification: a branch with no commits is rare; ignore.)
            return Ok(true);
        }
        if track.contains("ahead") {
            return Ok(true);
        }
    }
    Ok(false)
}

/// True if the given branch exists on the named remote.
pub fn branch_exists_on_remote(root: &Path, remote: &str, branch: &str) -> Result<bool> {
    let out = run_capture(
        "git",
        ["ls-remote", "--heads", remote, branch],
        Some(root),
    )?;
    Ok(!out.is_empty())
}
