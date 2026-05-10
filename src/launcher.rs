//! Launcher exec: chdir into the clone and replace this process with the launcher.

use anyhow::{Context, Result, bail};
use nix::unistd::execvp;
use std::ffi::CString;
use std::path::Path;

/// Resolve `launcher` against PATH and replace this process with it, with the
/// new working directory set to `dir`.
///
/// On success this function does not return; control transfers to the launcher.
/// On exec failure the partial state (chdir) is irrelevant because the binary
/// exits immediately afterward.
pub fn exec_launcher(dir: &Path, launcher: &str) -> Result<()> {
    // Resolve the launcher against PATH ourselves so we can give a friendly
    // error before we chdir.
    let resolved = which::which(launcher).with_context(|| {
        format!(
            "could not find `{launcher}` on PATH. Clone is ready at: {}",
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
    let argv0 = CString::new(launcher)?;
    // execvp signature wants &[&CStr]; we pass argv0 only — let the launcher
    // pick up additional args from its own logic if any.
    let args: Vec<&std::ffi::CStr> = vec![argv0.as_c_str()];
    let _ = execvp(&prog, &args).with_context(|| format!("execvp {launcher}"))?;
    // Unreachable on success.
    bail!("execvp returned unexpectedly");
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
