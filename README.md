# clonecode

Spin up isolated clones of a git repo and launch [Claude Code](https://claude.com/claude-code) (or any other tool) in them — so you can run several agents in parallel without them stepping on each other's working trees.

```
$ cd ~/code/myrepo
$ clonecode
→ git clone git@github.com:acme/myrepo.git ~/Documents/Projects/Personal/myrepo/purple-elephant
→ claude (cwd: ~/Documents/Projects/Personal/myrepo/purple-elephant)
```

When `claude` exits, control returns to your original shell at its original cwd.

## Install

```bash
curl -fsSL https://clonecode.io/install.sh | sh
```

This downloads a prebuilt binary for your OS/arch (macOS arm64/x64, Linux x64/arm64) into `~/.local/bin/clonecode`. The script verifies a SHA-256 checksum from the same release.

Override the install dir or pin a version:

```bash
CLONECODE_INSTALL_DIR=/usr/local/bin curl -fsSL https://clonecode.io/install.sh | sh
CLONECODE_VERSION=v0.1.0           curl -fsSL https://clonecode.io/install.sh | sh
```

Or build from source — requires Rust ≥ 1.74:

```bash
git clone https://github.com/seansackowitz/clonecode.git
cd clonecode
cargo build --release
cp target/release/clonecode ~/.local/bin/clonecode
```

Verify:

```bash
clonecode --help
```

`git` must be on PATH. `git-lfs` is optional (auto-detected per repo).

## Setup

```bash
clonecode setup
```

Interactive wizard. Walks you through:

- `defaultTargetDir` — the parent dir clones land in (with Tab path autocomplete).
- `defaultLauncher` — what runs in each new clone (default `claude`).
- Shell tab completion — opt-in install for zsh/bash/fish. Appends a guarded block to your shell rc; re-running is idempotent.

After completion is installed and you restart your shell, `clonecode <TAB>` lists subcommands and flags, and `clonecode rm <TAB>` / `clonecode cd <TAB>` complete to the actual clone names for the current repo.

To install completion manually without the wizard:

```bash
# zsh
echo 'command -v clonecode >/dev/null && source <(COMPLETE=zsh clonecode)' >> ~/.zshrc
# bash
echo 'command -v clonecode >/dev/null && source <(COMPLETE=bash clonecode)' >> ~/.bashrc
# fish
echo 'command -v clonecode >/dev/null; and COMPLETE=fish clonecode | source' >> ~/.config/fish/completions/clonecode.fish
```

The `command -v` guard makes the rc line safe across upgrades — if `clonecode` is ever missing or broken, the shell silently has no completion instead of hanging at startup.

## Usage

### Make a new clone

| Command | Result |
|---|---|
| `clonecode` | Random name (`amber-otter`) on the default branch. |
| `clonecode auth-refactor` | Dir = `auth-refactor`, default branch. |
| `clonecode -b feature/login` | Dir + branch = `feature-login` (slashes sanitized). |
| `clonecode hotfix -b release/1.2` | Dir = `hotfix`, branch = `release/1.2`. |

`-b <branch>`: if the branch exists on the remote, it's checked out; otherwise it's created off the default branch.

Clones land at `<targetDir>/<repo-name>/<clone-name>/`. The target dir is configured per repo (you'll be prompted on first use; pre-filled with `defaultTargetDir` if set).

### Pass args to the launcher

The launcher string is shell-tokenized: the first word is the program (resolved on `PATH`), the rest are flags.

```bash
# Bake flags into the default for every clone:
#   ~/.config/clonecode/config.json → "defaultLauncher": "claude --dangerously-skip-permissions"

# Override per invocation:
clonecode --launcher "claude --resume"

# Append ad-hoc args after `--` (combined with whatever the launcher string already has):
clonecode my-clone -- --resume abc123
clonecode cd my-clone -- --resume abc123
```

Quoted args are honored (`--launcher 'claude --pre-prompt "hi there"'`).

### Manage existing clones

| Command | Result |
|---|---|
| `clonecode list` | List clones for the current repo. |
| `clonecode list --all` | List clones for every configured repo. |
| `clonecode cd auth-refactor` | Reattach: chdir + launch the launcher in an existing clone. |
| `clonecode rm auth-refactor` | Delete a clone. Refuses if dirty or has unpushed commits — pass `--force` to delete anyway. |

### Edit config

```bash
clonecode config
```

Interactive prompts walk you through globals and per-repo settings.

## Configuration

`~/.config/clonecode/config.json`:

```json
{
  "defaultTargetDir": "~/Documents/Projects/Personal",
  "defaultLauncher": "claude",
  "repos": {
    "git@github.com:acme/myrepo": {
      "targetDir": "~/Documents/Projects/Work",
      "postClone": "bun install",
      "recurseSubmodules": false,
      "untrackedAllowlist": [".env", ".env.local"],
      "launcher": "claude"
    }
  }
}
```

| Field | Meaning |
|---|---|
| `defaultTargetDir` | Pre-fills the prompt for new repos. |
| `defaultLauncher` | Command exec'd in each clone (default `claude`). |
| `repos[<key>].targetDir` | Parent dir for this repo's clones (`<targetDir>/<repo-name>/<clone-name>/`). |
| `repos[<key>].postClone` | Shell command run in the clone after setup. |
| `repos[<key>].recurseSubmodules` | Pass `--recurse-submodules` to `git clone`. |
| `repos[<key>].untrackedAllowlist` | Globs of untracked/ignored files copied from the source into the clone. |
| `repos[<key>].launcher` | Per-repo launcher override. |

The repo key is the normalized remote URL (origin first, then any other remote, with trailing `/` and `.git` stripped). Repos with no remotes are stored as `local:<absolute-path>`.

## Behavior

- **Source selection.** `origin` if it exists; else the only non-origin remote; else interactive picker (or `--remote <name>`); else fall back to `git clone <local-source-path>`.
- **Branch.** No `-b` → leave HEAD wherever `git clone` puts it. With `-b foo`: checkout `foo` if it exists on the remote, else create it off default.
- **LFS.** If `.gitattributes` mentions LFS and `git-lfs` is on PATH, `git lfs pull` runs automatically.
- **Untracked allowlist.** After clone, files matching `untrackedAllowlist` globs are copied from source root into the clone (respecting subdirs; `.git` is skipped).
- **postClone.** Runs in the clone with `sh -c`. Failure aborts and cleans up.
- **Failure recovery.** Any failure between `git clone` and the launcher exec rms the partial clone and exits non-zero.
- **Launcher missing.** If the launcher isn't on PATH, the clone is left in place and an error printed. The clone is *not* deleted.
- **Reattach.** If the target name already exists, you'll be prompted: reuse / rename / abort.
- **No git repo.** If you run `clonecode` outside any repo, it offers a picker of configured repos, plus an option to enter a fresh remote URL.

## Why

Running multiple Claude Code sessions on the same checkout means every agent fights every other agent's edits. Worktrees solve this for git, but Claude Code (and most other tools) read files independently of git plumbing, so worktree state can still confuse them. A full per-task clone is heavier on disk but keeps every agent's view clean.
