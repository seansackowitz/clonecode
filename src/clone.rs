//! Main clone flow: discover, resolve, clone, branch, LFS, allowlist, postClone, exec.

use crate::cli::CloneArgs;
use crate::config::{Config, RepoConfig, expand_path};
use crate::launcher::exec_launcher;
use crate::path_complete::DirPathCompleter;
use crate::repo::{
    self, CloneSource, MultipleRemotes, SourceRepo, branch_exists_on_remote,
    repo_key_from_source, repo_name_from_url,
};
use crate::util::{run_capture, run_inherit};
use crate::wordlist;
use anyhow::{Context, Result, bail};
use inquire::{Confirm, Select, Text};
use std::fs;
use std::path::{Path, PathBuf};

pub fn run(args: CloneArgs) -> Result<()> {
    let mut cfg = Config::load()?;

    // ──────────────────────────────────────────────────────────────────────
    // 1. Discover the source repo (or, if not in one, offer the launcher menu).
    // ──────────────────────────────────────────────────────────────────────
    let cwd = std::env::current_dir().context("getting cwd")?;
    let source = match repo::discover(&cwd, args.remote.as_deref()) {
        Ok(s) => s,
        Err(e) => {
            // Two recoverable cases: not in a repo, or multiple remotes with no preference.
            if let Some(MultipleRemotes(remotes)) = e.downcast_ref::<MultipleRemotes>() {
                let pick = Select::new("Pick a remote:", remotes.clone()).prompt()?;
                repo::discover(&cwd, Some(&pick))?
            } else if e.to_string().contains("not inside a git repository") {
                pick_or_add_repo(&mut cfg)?
            } else {
                return Err(e);
            }
        }
    };

    // ──────────────────────────────────────────────────────────────────────
    // 2. Resolve repo config (prompt + persist on first encounter).
    // ──────────────────────────────────────────────────────────────────────
    let repo_cfg = ensure_repo_config(&mut cfg, &source)?;

    // ──────────────────────────────────────────────────────────────────────
    // 3. Resolve clone name + branch.
    // ──────────────────────────────────────────────────────────────────────
    let target_parent = expand_path(
        repo_cfg
            .target_dir
            .as_deref()
            .context("target_dir not set after configuration")?,
    )?
    .join(&source.name);

    fs::create_dir_all(&target_parent)
        .with_context(|| format!("creating {}", target_parent.display()))?;

    let clone_name = match (&args.name, &args.branch) {
        (Some(n), _) => n.clone(),
        (None, Some(b)) => sanitize_dir_name(b),
        (None, None) => wordlist::generate_unique(5, |candidate| {
            !target_parent.join(candidate).exists()
        }),
    };

    let clone_path = target_parent.join(&clone_name);

    // ──────────────────────────────────────────────────────────────────────
    // 4. Collision handling.
    // ──────────────────────────────────────────────────────────────────────
    let clone_path = if clone_path.exists() {
        match handle_collision(&clone_path)? {
            CollisionChoice::Reuse => {
                // Skip clone; jump to launcher.
                let launcher = args
                    .launcher
                    .clone()
                    .unwrap_or_else(|| cfg.launcher_for(&source.repo_key).to_string());
                println!("Reusing existing clone at {}", clone_path.display());
                exec_launcher(&clone_path, &launcher, &args.launcher_args)?;
                unreachable!();
            }
            CollisionChoice::Rename(new_name) => target_parent.join(new_name),
            CollisionChoice::Abort => bail!("aborted"),
        }
    } else {
        clone_path
    };

    // ──────────────────────────────────────────────────────────────────────
    // 5. Clone — wrapped in a transactional guard that rm -rf's on failure.
    // ──────────────────────────────────────────────────────────────────────
    let guard = CleanupGuard::new(clone_path.clone());
    do_clone(&source, &clone_path, repo_cfg.recurse_submodules)?;

    // ──────────────────────────────────────────────────────────────────────
    // 6. Branch handling.
    // ──────────────────────────────────────────────────────────────────────
    if let Some(branch) = &args.branch {
        match &source.clone_source {
            CloneSource::Remote { name, .. } => {
                let exists =
                    branch_exists_on_remote(&clone_path, name, branch).unwrap_or(false);
                if exists {
                    if !run_inherit(
                        "git",
                        ["checkout", branch],
                        Some(&clone_path),
                    )? {
                        bail!("git checkout {branch} failed");
                    }
                } else if !run_inherit(
                    "git",
                    ["checkout", "-b", branch],
                    Some(&clone_path),
                )? {
                    bail!("git checkout -b {branch} failed");
                }
            }
            CloneSource::Local { .. } => {
                // Local source: just try to check out, fall back to creating new.
                let exists = run_capture(
                    "git",
                    ["rev-parse", "--verify", branch],
                    Some(&clone_path),
                )
                .is_ok();
                let cmd: &[&str] = if exists {
                    &["checkout", branch]
                } else {
                    &["checkout", "-b", branch]
                };
                if !run_inherit("git", cmd.iter().copied(), Some(&clone_path))? {
                    bail!("git checkout for branch `{branch}` failed");
                }
            }
        }
    }

    // ──────────────────────────────────────────────────────────────────────
    // 7. LFS auto-detect.
    // ──────────────────────────────────────────────────────────────────────
    if has_lfs_attributes(&clone_path) {
        if which_exists("git-lfs") {
            if !run_inherit("git", ["lfs", "pull"], Some(&clone_path))? {
                eprintln!("warning: `git lfs pull` failed; continuing.");
            }
        } else {
            eprintln!(
                "warning: repo uses LFS but `git-lfs` is not installed; skipping LFS pull."
            );
        }
    }

    // ──────────────────────────────────────────────────────────────────────
    // 8. Untracked allowlist copy from source repo.
    // ──────────────────────────────────────────────────────────────────────
    copy_allowlist(&source.root, &clone_path, &repo_cfg.untracked_allowlist)?;

    // ──────────────────────────────────────────────────────────────────────
    // 9. postClone hook.
    // ──────────────────────────────────────────────────────────────────────
    if let Some(cmd) = repo_cfg.post_clone.as_deref().filter(|s| !s.is_empty()) {
        println!("→ running postClone: {cmd}");
        if !run_inherit("sh", ["-c", cmd], Some(&clone_path))? {
            bail!("postClone command failed: {cmd}");
        }
    }

    // ──────────────────────────────────────────────────────────────────────
    // 10. Disarm cleanup; persist any config changes; exec the launcher.
    // ──────────────────────────────────────────────────────────────────────
    guard.disarm();
    cfg.save()?;

    let launcher = args
        .launcher
        .clone()
        .unwrap_or_else(|| cfg.launcher_for(&source.repo_key).to_string());

    let extra = if args.launcher_args.is_empty() {
        String::new()
    } else {
        format!(" {}", shell_words::join(&args.launcher_args))
    };
    println!("→ {}{} (cwd: {})", launcher, extra, clone_path.display());
    exec_launcher(&clone_path, &launcher, &args.launcher_args)?;
    unreachable!();
}

// ──────────────────────────────────────────────────────────────────────────
// Helpers
// ──────────────────────────────────────────────────────────────────────────

fn ensure_repo_config(cfg: &mut Config, source: &SourceRepo) -> Result<RepoConfig> {
    if let Some(rc) = cfg.repos.get(&source.repo_key) {
        if rc.target_dir.is_some() {
            return Ok(rc.clone());
        }
    }

    let default_hint = cfg.default_target_dir.clone().unwrap_or_default();
    let prompt = format!(
        "First time cloning `{}`. Where should clones live?",
        source.name
    );
    let mut input = Text::new(&prompt)
        .with_help_message("Parent dir; clones will go in <this>/<repo-name>/<clone-name>/")
        .with_autocomplete(DirPathCompleter);
    if !default_hint.is_empty() {
        // `with_default` renders the visible `(default: …)` hint and accepts an
        // empty submission; `with_initial_value` pre-fills the buffer so the
        // user can tweak the path inline without retyping it.
        input = input
            .with_default(&default_hint)
            .with_initial_value(&default_hint);
    }
    let target = input.prompt()?;
    let target = target.trim().to_string();
    if target.is_empty() {
        bail!("target dir is required");
    }

    // If the user has no global default yet, offer to bootstrap one from this
    // entry — so future first-run prompts have something to pre-fill.
    if cfg
        .default_target_dir
        .as_deref()
        .map(str::is_empty)
        .unwrap_or(true)
    {
        let save_default = Confirm::new("Save this as your global default target dir?")
            .with_default(true)
            .with_help_message("Pre-fills the prompt the next time you clone a new repo.")
            .prompt()
            .unwrap_or(false);
        if save_default {
            cfg.default_target_dir = Some(target.clone());
        }
    }

    let entry = cfg.repos.entry(source.repo_key.clone()).or_default();
    entry.target_dir = Some(target);
    let snapshot = entry.clone();
    cfg.save()?;
    Ok(snapshot)
}

fn pick_or_add_repo(cfg: &mut Config) -> Result<SourceRepo> {
    use std::collections::BTreeSet;
    let mut options: Vec<String> = cfg.repos.keys().cloned().collect();
    options.sort();
    let dedup: BTreeSet<String> = options.into_iter().collect();
    let mut options: Vec<String> = dedup.into_iter().collect();
    const ADD_NEW: &str = "[Enter a new remote URL…]";
    options.push(ADD_NEW.to_string());

    let pick = Select::new(
        "Not in a git repo. Pick a configured repo to clone:",
        options,
    )
    .prompt()?;

    if pick == ADD_NEW {
        let url = Text::new("Remote URL to clone:").prompt()?;
        let url = url.trim().to_string();
        if url.is_empty() {
            bail!("URL required");
        }
        let src = CloneSource::Remote {
            name: "origin".to_string(),
            url: url.clone(),
        };
        let name = repo_name_from_url(&url);
        let key = repo_key_from_source(&src);
        return Ok(SourceRepo {
            root: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            name,
            clone_source: src,
            repo_key: key,
        });
    }

    // Reconstruct a SourceRepo from a stored key. Local-prefixed keys round-trip
    // back to a Local source; everything else is treated as a URL.
    let src = if let Some(rest) = pick.strip_prefix("local:") {
        CloneSource::Local {
            path: PathBuf::from(rest),
        }
    } else {
        CloneSource::Remote {
            name: "origin".to_string(),
            url: pick.clone(),
        }
    };
    let name = match &src {
        CloneSource::Remote { url, .. } => repo_name_from_url(url),
        CloneSource::Local { path } => path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "repo".to_string()),
    };
    Ok(SourceRepo {
        root: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        name,
        clone_source: src,
        repo_key: pick,
    })
}

enum CollisionChoice {
    Reuse,
    Rename(String),
    Abort,
}

fn handle_collision(existing: &Path) -> Result<CollisionChoice> {
    let pick = Select::new(
        &format!("Path already exists: {}", existing.display()),
        vec!["reuse (cd into it)", "rename", "abort"],
    )
    .prompt()?;
    Ok(match pick {
        "reuse (cd into it)" => CollisionChoice::Reuse,
        "rename" => {
            let new_name = Text::new("New clone name:").prompt()?;
            CollisionChoice::Rename(sanitize_dir_name(new_name.trim()))
        }
        _ => CollisionChoice::Abort,
    })
}

fn do_clone(source: &SourceRepo, dest: &Path, recurse_submodules: bool) -> Result<()> {
    let dest_str = dest.to_string_lossy().to_string();
    let mut args: Vec<String> = vec!["clone".to_string()];
    if recurse_submodules {
        args.push("--recurse-submodules".to_string());
    }
    let src_arg = match &source.clone_source {
        CloneSource::Remote { url, .. } => url.clone(),
        CloneSource::Local { path } => path.to_string_lossy().to_string(),
    };
    args.push(src_arg);
    args.push(dest_str);

    println!("→ git {}", args.join(" "));
    if !run_inherit("git", args, None)? {
        bail!("git clone failed");
    }
    Ok(())
}

fn has_lfs_attributes(clone_path: &Path) -> bool {
    let attrs = clone_path.join(".gitattributes");
    let Ok(text) = fs::read_to_string(&attrs) else {
        return false;
    };
    text.lines()
        .any(|l| l.contains("filter=lfs") || l.contains("diff=lfs") || l.contains("merge=lfs"))
}

fn copy_allowlist(source_root: &Path, dest: &Path, patterns: &[String]) -> Result<()> {
    if patterns.is_empty() {
        return Ok(());
    }
    use glob::Pattern;
    let compiled: Vec<Pattern> = patterns
        .iter()
        .filter_map(|p| Pattern::new(p).ok())
        .collect();
    if compiled.is_empty() {
        return Ok(());
    }
    walk_and_copy(source_root, source_root, dest, &compiled)
}

fn walk_and_copy(
    source_root: &Path,
    cur: &Path,
    dest_root: &Path,
    patterns: &[glob::Pattern],
) -> Result<()> {
    // Skip the .git directory entirely.
    if cur.file_name().map(|n| n == ".git").unwrap_or(false) {
        return Ok(());
    }
    let entries = match fs::read_dir(cur) {
        Ok(e) => e,
        Err(_) => return Ok(()),
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.file_name().map(|n| n == ".git").unwrap_or(false) {
            continue;
        }
        let rel = match p.strip_prefix(source_root) {
            Ok(r) => r.to_path_buf(),
            Err(_) => continue,
        };
        let rel_str = rel.to_string_lossy();
        let matches = patterns.iter().any(|pat| pat.matches(&rel_str));
        let ft = entry.file_type().ok();
        if matches {
            let target = dest_root.join(&rel);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).ok();
            }
            if ft.map(|t| t.is_dir()).unwrap_or(false) {
                copy_dir_recursive(&p, &target)?;
            } else {
                fs::copy(&p, &target).with_context(|| {
                    format!("copying {} → {}", p.display(), target.display())
                })?;
            }
            // Don't descend into matched directories; they were copied wholesale.
            continue;
        }
        if ft.map(|t| t.is_dir()).unwrap_or(false) {
            walk_and_copy(source_root, &p, dest_root, patterns)?;
        }
    }
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        let ft = entry.file_type()?;
        if ft.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else if ft.is_symlink() {
            // Best-effort: read link target and recreate.
            if let Ok(target) = fs::read_link(&from) {
                let _ = std::os::unix::fs::symlink(target, &to);
            }
        } else {
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

fn which_exists(name: &str) -> bool {
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            if dir.join(name).is_file() {
                return true;
            }
        }
    }
    false
}

fn sanitize_dir_name(s: &str) -> String {
    // Branches can contain `/`, but directory names with `/` would create
    // nested dirs. Replace `/` with `-` and strip whitespace.
    let cleaned: String = s
        .trim()
        .chars()
        .map(|c| match c {
            '/' | '\\' => '-',
            c if c.is_whitespace() => '-',
            c => c,
        })
        .collect();
    cleaned
}

/// RAII cleanup: rm -rf's the path on drop unless `disarm()` is called.
struct CleanupGuard {
    path: PathBuf,
    armed: bool,
}

impl CleanupGuard {
    fn new(path: PathBuf) -> Self {
        Self { path, armed: true }
    }
    fn disarm(mut self) {
        self.armed = false;
    }
}

impl Drop for CleanupGuard {
    fn drop(&mut self) {
        if self.armed && self.path.exists() {
            let _ = fs::remove_dir_all(&self.path);
            eprintln!("cleaned up partial clone at {}", self.path.display());
        }
    }
}
