//! `clonecode setup` — first-run wizard.
//!
//! Walks through three optional sections:
//!   1. `defaultTargetDir` (with path autocomplete)
//!   2. `defaultLauncher`
//!   3. shell tab-completion install (zsh / bash / fish)
//!
//! Section 3 appends a guarded block to the user's shell rc — idempotent via
//! marker comments so re-running the wizard is safe.

use crate::config::{Config, DEFAULT_LAUNCHER};
use crate::path_complete::DirPathCompleter;
use anyhow::{Context, Result, bail};
use inquire::{Select, Text};
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::Path;

const MARKER_BEGIN: &str = "# >>> clonecode tab completion >>>";
const MARKER_END: &str = "# <<< clonecode tab completion <<<";

pub fn run() -> Result<()> {
    println!("Welcome! This wizard configures clonecode's global defaults and");
    println!("optionally installs shell tab completion.\n");

    let mut cfg = Config::load()?;
    set_default_target_dir(&mut cfg)?;
    set_default_launcher(&mut cfg)?;
    cfg.save()?;
    println!();

    install_completion()?;

    println!("\nDone. Run `clonecode` from inside any git repo to clone + launch.");
    Ok(())
}

fn set_default_target_dir(cfg: &mut Config) -> Result<()> {
    let cur = cfg.default_target_dir.clone().unwrap_or_default();
    let mut input = Text::new("Default target dir:")
        .with_autocomplete(DirPathCompleter)
        .with_help_message("Pre-fills the prompt for new repos. Leave empty to skip.");
    if !cur.is_empty() {
        input = input.with_initial_value(&cur);
    }
    let new = input.prompt()?;
    let new = new.trim();
    cfg.default_target_dir = if new.is_empty() {
        None
    } else {
        Some(new.to_string())
    };
    Ok(())
}

fn set_default_launcher(cfg: &mut Config) -> Result<()> {
    let cur = cfg
        .default_launcher
        .clone()
        .unwrap_or_else(|| DEFAULT_LAUNCHER.to_string());
    let new = Text::new("Default launcher:")
        .with_initial_value(&cur)
        .with_help_message("Command exec'd in each new clone. `claude` is the default.")
        .prompt()?;
    let new = new.trim();
    cfg.default_launcher = if new.is_empty() || new == DEFAULT_LAUNCHER {
        None
    } else {
        Some(new.to_string())
    };
    Ok(())
}

fn install_completion() -> Result<()> {
    let detected = detect_shell();
    let detected_label = detected.unwrap_or("(unknown)");
    let prompt = format!("Install shell tab completion? (detected: {detected_label})");

    let pick = Select::new(
        &prompt,
        vec!["zsh", "bash", "fish", "skip"],
    )
    .with_starting_cursor(starting_cursor(detected))
    .prompt()?;

    match pick {
        "skip" => {
            println!("Skipped. You can re-run `clonecode setup` any time.");
            Ok(())
        }
        shell => install_for_shell(shell),
    }
}

fn detect_shell() -> Option<&'static str> {
    let shell = std::env::var("SHELL").ok()?;
    let bin = Path::new(&shell).file_name()?.to_string_lossy().into_owned();
    match bin.as_str() {
        "zsh" => Some("zsh"),
        "bash" => Some("bash"),
        "fish" => Some("fish"),
        _ => None,
    }
}

fn starting_cursor(detected: Option<&str>) -> usize {
    match detected {
        Some("zsh") => 0,
        Some("bash") => 1,
        Some("fish") => 2,
        _ => 3, // "skip"
    }
}

/// Per-shell rc path + the body to install. Body uses the env-var entry point
/// from `clap_complete::CompleteEnv`: `COMPLETE=<shell> <bin>` prints the
/// shell-side glue, which is then sourced.
fn install_for_shell(shell: &str) -> Result<()> {
    // Each body guards on `command -v clonecode` so a stale or missing binary
    // can never hang an interactive shell at startup — the worst case becomes
    // "no completion" instead of "shell stuck waiting on stdin."
    let home = dirs::home_dir().context("could not determine home directory")?;
    let (rc_path, body) = match shell {
        "zsh" => (
            home.join(".zshrc"),
            "command -v clonecode >/dev/null && source <(COMPLETE=zsh clonecode)".to_string(),
        ),
        "bash" => (
            home.join(".bashrc"),
            "command -v clonecode >/dev/null && source <(COMPLETE=bash clonecode)".to_string(),
        ),
        "fish" => (
            home.join(".config/fish/completions/clonecode.fish"),
            // Fish: `;and` is fish's short-circuit AND.
            "command -v clonecode >/dev/null; and COMPLETE=fish clonecode | source".to_string(),
        ),
        other => bail!("unsupported shell: {other}"),
    };
    install_rc_block(&rc_path, &body)?;
    println!(
        "Installed completion in {}.\nRestart your shell (or `exec {shell}`) to activate.",
        rc_path.display()
    );
    Ok(())
}

/// Append a guarded block to `rc_path`, or report it's already installed.
/// Creates parent dirs and the file if missing.
fn install_rc_block(rc_path: &Path, body: &str) -> Result<()> {
    if let Some(parent) = rc_path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    let existing = fs::read_to_string(rc_path).unwrap_or_default();
    if existing.contains(MARKER_BEGIN) {
        println!("clonecode completion is already installed in {}.", rc_path.display());
        return Ok(());
    }
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(rc_path)
        .with_context(|| format!("opening {}", rc_path.display()))?;
    // Leading newline guards against an rc that doesn't end in one.
    let block = format!("\n{MARKER_BEGIN}\n{body}\n{MARKER_END}\n");
    f.write_all(block.as_bytes())
        .with_context(|| format!("writing to {}", rc_path.display()))?;
    Ok(())
}
