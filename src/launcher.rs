//! Launcher exec: chdir into the clone and replace this process with the launcher.

use anyhow::{Context, Result, bail};
use nix::unistd::execvp;
use std::ffi::CString;
use std::path::Path;

/// Resolve `launcher` against PATH and replace this process with it, with the
/// new working directory set to `dir`.
///
/// `launcher` is shell-tokenized: the first token is the program (resolved on
/// PATH), and any remaining tokens become argv. `extra_args` is appended after
/// those — typically populated from a CLI `-- <args>` passthrough.
///
/// Examples (config / `--launcher` value → argv):
///   `"claude"`                                    → `[claude]`
///   `"claude --dangerously-skip-permissions"`     → `[claude, --dangerously-skip-permissions]`
///   `"claude --pre-prompt 'hi there'"` + `[]`     → `[claude, --pre-prompt, hi there]`
///
/// On success this function does not return; control transfers to the launcher.
/// On exec failure the partial state (chdir) is irrelevant because the binary
/// exits immediately afterward.
pub fn exec_launcher(dir: &Path, launcher: &str, extra_args: &[String]) -> Result<()> {
    let mut tokens = shell_words::split(launcher)
        .with_context(|| format!("parsing launcher command `{launcher}`"))?;
    if tokens.is_empty() {
        bail!("launcher command is empty");
    }
    let prog_name = tokens.remove(0);
    tokens.extend(extra_args.iter().cloned());

    // Resolve the program against PATH ourselves so we can give a friendly
    // error before we chdir.
    let resolved = which::which(&prog_name).with_context(|| {
        format!(
            "could not find `{prog_name}` on PATH. Clone is ready at: {}",
            dir.display()
        )
    });
    let resolved = match resolved {
        Ok(p) => p,
        Err(e) => bail!("{e}"),
    };

    std::env::set_current_dir(dir)
        .with_context(|| format!("chdir to {}", dir.display()))?;

    let prog = CString::new(resolved.as_os_str().as_encoded_bytes())?;
    let argv0 = CString::new(prog_name.clone())?;
    let arg_cstrings: Vec<CString> = tokens
        .iter()
        .map(|s| CString::new(s.as_str()))
        .collect::<std::result::Result<_, _>>()
        .context("launcher arg contained a NUL byte")?;
    let mut args: Vec<&std::ffi::CStr> = vec![argv0.as_c_str()];
    args.extend(arg_cstrings.iter().map(|c| c.as_c_str()));
    let _ = execvp(&prog, &args).with_context(|| format!("execvp {prog_name}"))?;
    // Unreachable on success.
    bail!("execvp returned unexpectedly");
}

/// Tokenize a launcher string into (prog, args). Public for tests; the live
/// path goes through `exec_launcher` which inlines this.
#[cfg(test)]
fn split_launcher(launcher: &str) -> Result<(String, Vec<String>)> {
    let mut tokens = shell_words::split(launcher)
        .with_context(|| format!("parsing launcher command `{launcher}`"))?;
    if tokens.is_empty() {
        bail!("launcher command is empty");
    }
    let prog = tokens.remove(0);
    Ok((prog, tokens))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_program() {
        let (p, a) = split_launcher("claude").unwrap();
        assert_eq!(p, "claude");
        assert!(a.is_empty());
    }

    #[test]
    fn program_with_flags() {
        let (p, a) = split_launcher("claude --dangerously-skip-permissions").unwrap();
        assert_eq!(p, "claude");
        assert_eq!(a, vec!["--dangerously-skip-permissions"]);
    }

    #[test]
    fn quoted_arg_with_space() {
        let (p, a) = split_launcher(r#"claude --pre-prompt "hi there""#).unwrap();
        assert_eq!(p, "claude");
        assert_eq!(a, vec!["--pre-prompt", "hi there"]);
    }

    #[test]
    fn empty_launcher_errors() {
        assert!(split_launcher("   ").is_err());
    }
}

// Tiny inline `which` to avoid pulling another crate. Returns the first PATH
// entry containing an executable file named `name`.
mod which {
    use anyhow::{Result, anyhow};
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    pub fn which(name: &str) -> Result<PathBuf> {
        // Absolute or relative path: trust caller.
        if name.contains('/') {
            let p = PathBuf::from(name);
            if p.is_file() {
                return Ok(p);
            }
            return Err(anyhow!("{name} is not a file"));
        }
        let path = std::env::var_os("PATH").ok_or_else(|| anyhow!("PATH not set"))?;
        for dir in std::env::split_paths(&path) {
            let candidate = dir.join(name);
            if let Ok(meta) = std::fs::metadata(&candidate) {
                if meta.is_file() && meta.permissions().mode() & 0o111 != 0 {
                    return Ok(candidate);
                }
            }
        }
        Err(anyhow!("not found"))
    }
}
