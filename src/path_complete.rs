//! Tab-autocomplete for directory paths in `inquire::Text` prompts.
//!
//! Splits the input at the last `/` into a parent + filename-prefix, lists
//! directories in the parent matching that prefix, and offers them as
//! suggestions with a trailing `/` so tabbing keeps drilling deeper.
//! `~/`-prefixed paths expand to `$HOME` for the filesystem read but the `~/`
//! is preserved in the suggestion text.

use anyhow::Result;
use inquire::Autocomplete;
use inquire::CustomUserError;
use inquire::autocompletion::Replacement;
use std::fs;
use std::path::PathBuf;

const MAX_SUGGESTIONS: usize = 25;

#[derive(Clone, Default)]
pub struct DirPathCompleter;

impl Autocomplete for DirPathCompleter {
    fn get_suggestions(&mut self, input: &str) -> Result<Vec<String>, CustomUserError> {
        Ok(suggest(input))
    }

    fn get_completion(
        &mut self,
        _input: &str,
        highlighted_suggestion: Option<String>,
    ) -> Result<Replacement, CustomUserError> {
        // When the user accepts a highlighted suggestion (Tab/Enter on a list
        // item), replace the buffer with it. Otherwise leave input untouched.
        Ok(highlighted_suggestion)
    }
}

fn suggest(input: &str) -> Vec<String> {
    // Bare `~` — offer `~/` so the user can keep tabbing into $HOME.
    if input == "~" {
        return vec!["~/".to_string()];
    }

    // Split at the last `/`: everything up to and including it is the parent
    // (kept verbatim in suggestions); the rest is the filename prefix to match.
    let (display_parent, name_prefix) = match input.rfind('/') {
        Some(i) => (&input[..=i], &input[i + 1..]),
        None => ("", input),
    };

    let fs_parent = match expand_to_fs_path(display_parent) {
        Some(p) => p,
        None => return Vec::new(),
    };

    let entries = match fs::read_dir(&fs_parent) {
        Ok(e) => e,
        Err(_) => return Vec::new(),
    };

    // Only show dotfile entries when the user has explicitly typed a leading
    // dot — otherwise they're noise.
    let show_hidden = name_prefix.starts_with('.');

    let mut out: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let ft = e.file_type().ok()?;
            if !ft.is_dir() {
                return None;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if !show_hidden && name.starts_with('.') {
                return None;
            }
            if !name.starts_with(name_prefix) {
                return None;
            }
            Some(format!("{display_parent}{name}/"))
        })
        .collect();
    out.sort();
    out.truncate(MAX_SUGGESTIONS);
    out
}

/// Resolve a displayed parent string (possibly `~/`-prefixed, possibly empty
/// meaning "current dir") to a real filesystem path for `read_dir`.
fn expand_to_fs_path(display_parent: &str) -> Option<PathBuf> {
    if display_parent.is_empty() {
        return Some(PathBuf::from("."));
    }
    if let Some(rest) = display_parent.strip_prefix("~/") {
        let home = dirs::home_dir()?;
        // `home.join("")` is `home`, which is what we want for input `~/`.
        return Some(home.join(rest));
    }
    Some(PathBuf::from(display_parent))
}
