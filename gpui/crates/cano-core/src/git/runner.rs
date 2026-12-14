//! Spawns `git` the way the Electron build's simple-git setup did (`src/main/git/repo.ts`).

use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::time::Instant;

use tokio::process::Command;

/// Ambient variables that would change what git does behind the app's back (the user's editor/pager, stray config paths). The
/// Electron build strips the same list because simple-git's environment guard rejected them; keeping the strip here keeps git's
/// behaviour identical across shells.
const GUARDED_AMBIENT_ENV_KEYS: &[&str] = &[
    "EDITOR",
    "VISUAL",
    "PAGER",
    "GIT_PAGER",
    "GIT_CONFIG",
    "GIT_CONFIG_GLOBAL",
    "GIT_CONFIG_SYSTEM",
    "GIT_CONFIG_PARAMETERS",
    "GIT_EXEC_PATH",
    "GIT_EXTERNAL_DIFF",
    "GIT_PROXY_COMMAND",
    "GIT_TEMPLATE_DIR",
    "GIT_SSH",
    "PREFIX",
    "GIT_ASKPASS",
    "SSH_ASKPASS",
];

/// Prepended to every git invocation. Without it git octal-quotes non-ASCII paths in `--raw`, `--name-status`, `--numstat` and
/// `log` output (`"\340\270\240….txt"`), so a Thai file name shows as escapes and its diff, looked up by that name, comes back empty.
/// A `-c` flag rather than `GIT_CONFIG_*` env, which the auth layer already uses for the GitHub extraheader.
const GLOBAL_ARGS: [&str; 2] = ["-c", "core.quotepath=false"];

/// Clean environment for local git operations — see `baseEnv()` in `src/main/git/repo.ts`.
///
/// - every `git*` variable is dropped (a stray `GIT_DIR` / `GIT_WORK_TREE` would point git at another repo);
/// - `GIT_OPTIONAL_LOCKS=0`: read-only refreshes (`status`, diffs) never take `index.lock`, so the watcher's refresh cannot collide
///   with a concurrent pull / merge.
pub fn base_env() -> HashMap<String, String> {
    let mut env: HashMap<String, String> = std::env::vars()
        .filter(|(key, _)| {
            !GUARDED_AMBIENT_ENV_KEYS.contains(&key.as_str())
                && !key.to_ascii_lowercase().starts_with("git")
        })
        .collect();
    env.insert("GIT_OPTIONAL_LOCKS".into(), "0".into());
    env
}

/// Runs `git <args>` in `dir` and returns stdout.
///
/// Error semantics follow simple-git so the renderer's error handling keeps working unchanged: a non-zero exit **with** stderr
/// rejects with stdout followed by stderr (simple-git's `getErrorMessage`, which is how `git push --porcelain`'s "(stale info)"
/// detail reaches the message); a non-zero exit with empty stderr still resolves with stdout (some flows, e.g. `stash pop`, rely on
/// reading stdout there).
pub async fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    git_with_env(dir, args, &[]).await
}

/// `git` with extra environment variables layered over `base_env()` (credentials, editors).
pub async fn git_with_env(
    dir: &Path,
    args: &[&str],
    extra_env: &[(&str, &str)],
) -> Result<String, String> {
    let started = Instant::now();
    let mut cmd = Command::new("git");
    cmd.args(GLOBAL_ARGS)
        .args(args)
        .current_dir(dir)
        .env_clear()
        .envs(base_env())
        .envs(extra_env.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    // A GUI process spawning a console program would flash a console window on Windows.
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW

    let output = cmd.output().await.map_err(|e| format!("spawn git: {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    log::debug!(target: "git", "git {} → {} in {}ms", crate::logger::mask_url(&args.join(" ")), output.status, started.elapsed().as_millis());
    if output.status.success() || stderr.is_empty() {
        Ok(stdout)
    } else {
        Err(stdout + &stderr)
    }
}

/// `git` returning raw stdout bytes (blobs, images). Fails on any non-zero exit.
pub async fn git_bytes(dir: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("git");
    cmd.args(GLOBAL_ARGS)
        .args(args)
        .current_dir(dir)
        .env_clear()
        .envs(base_env())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let output = cmd.output().await.map_err(|e| format!("spawn git: {e}"))?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(String::from_utf8_lossy(&output.stderr).into_owned())
    }
}

/// `git rev-parse --is-inside-work-tree` — simple-git's `checkIsRepo()`.
pub async fn is_repo(dir: &Path) -> bool {
    matches!(git(dir, &["rev-parse", "--is-inside-work-tree"]).await, Ok(out) if out.trim() == "true")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_env_strips_git_and_guarded_keys_and_disables_optional_locks() {
        // SAFETY: test-only, single-threaded access to the process env for these keys.
        unsafe {
            std::env::set_var("GIT_DIR", "/elsewhere");
            std::env::set_var("GITLAB_TOKEN", "x");
            std::env::set_var("EDITOR", "vim");
        }
        let env = base_env();
        assert!(!env.contains_key("GIT_DIR"));
        assert!(!env.contains_key("GITLAB_TOKEN"));
        assert!(!env.contains_key("EDITOR"));
        assert_eq!(env.get("GIT_OPTIONAL_LOCKS").map(String::as_str), Some("0"));
    }
}
