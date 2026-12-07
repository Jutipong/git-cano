//! Repo watcher — the mirror of `watchRepo` / `watchWorktree` / `emitRepoChanged` in `src/main/git/repo.ts`.
//!
//! - `.git` (top level, minus `index`, `*.lock`, `FETCH_HEAD`) + `.git/refs` (recursive) → `repo:changed(dir, "git")`, debounced 300ms.
//! - The worktree (recursive, minus everything under the root `.git`) → `repo:changed(dir, "worktree")`, debounced 300ms with a 2s
//!   max-wait so continuous writes cannot starve the panel. Only when Settings → "Watch working tree for changes" is on.
//! - Watcher errors are logged and dropped; focus refresh + auto-refresh in the renderer stay the fallback.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::time::Instant;

use crate::state::AppState;

const DEBOUNCE: Duration = Duration::from_millis(300);
const WORKTREE_MAX_WAIT: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Source {
    Git,
    Worktree,
}

impl Source {
    fn as_str(self) -> &'static str {
        match self {
            Source::Git => "git",
            Source::Worktree => "worktree",
        }
    }
}

#[derive(Default)]
struct RepoWatch {
    git: Vec<RecommendedWatcher>,
    worktree: Option<RecommendedWatcher>,
}

/// What the debounce task is told: a raw change, or a close/disable that must drop what is still waiting to fire.
enum Msg {
    Changed(String, Source),
    Drop(String, Option<Source>),
}

pub struct RepoWatcher {
    watches: Mutex<HashMap<String, RepoWatch>>,
    tx: UnboundedSender<Msg>,
    app: AppHandle,
}

/// `.git` top-level names that must not trigger a refresh (see the Electron watcher).
fn ignored_git_entry(name: &str) -> bool {
    name.is_empty() || name == "index" || name.ends_with(".lock") || name == "FETCH_HEAD"
}

/// True when `path` (absolute, as reported by the OS) is the root `.git` or inside it.
fn under_root_git(roots: &[PathBuf], path: &Path) -> bool {
    roots.iter().any(|root| match path.strip_prefix(root) {
        Ok(rel) => rel.components().next().is_some_and(|c| c.as_os_str() == ".git"),
        Err(_) => false,
    })
}

impl RepoWatcher {
    /// Starts the debounce task; events are emitted to the renderer as `repo:changed` with `[dir, source]`.
    pub fn new(app: AppHandle) -> Self {
        let (tx, mut rx) = unbounded_channel::<Msg>();
        let handle = app.clone();
        tauri::async_runtime::spawn(async move {
            // key → (first event of the burst, deadline)
            let mut pending: HashMap<(String, Source), (Instant, Instant)> = HashMap::new();
            let emit = |dir: &str, source: Source| {
                let _ = app.emit("repo:changed", json!([dir, source.as_str()]));
            };
            loop {
                let next = pending.values().map(|(_, deadline)| *deadline).min();
                tokio::select! {
                    event = rx.recv() => {
                        let Some(msg) = event else { break };
                        let (dir, source) = match msg {
                            Msg::Changed(dir, source) => (dir, source),
                            // Same as Electron's clearRepoChangeTimer: nothing may fire after the watcher is gone.
                            // Going through the channel keeps the order with events sent just before.
                            Msg::Drop(dir, only) => {
                                pending.retain(|(d, s), _| *d != dir || only.is_some_and(|o| o != *s));
                                continue;
                            }
                        };
                        let now = Instant::now();
                        let key = (dir, source);
                        let first = pending.get(&key).map(|(first, _)| *first).unwrap_or(now);
                        if source == Source::Worktree && now.duration_since(first) >= WORKTREE_MAX_WAIT {
                            pending.remove(&key);
                            emit(&key.0, source);
                        } else {
                            pending.insert(key, (first, now + DEBOUNCE));
                        }
                    }
                    _ = async { tokio::time::sleep_until(next.unwrap_or_else(Instant::now)).await }, if next.is_some() => {
                        let now = Instant::now();
                        let due: Vec<_> = pending.iter().filter(|(_, (_, d))| *d <= now).map(|(k, _)| k.clone()).collect();
                        for key in due {
                            pending.remove(&key);
                            emit(&key.0, key.1);
                        }
                    }
                }
            }
        });
        RepoWatcher {
            watches: Mutex::new(HashMap::new()),
            tx,
            app: handle,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, RepoWatch>> {
        self.watches.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn make_watcher(&self, dir: &str, source: Source, filter: impl Fn(&Path) -> bool + Send + 'static) -> Option<RecommendedWatcher> {
        let tx = self.tx.clone();
        let owned = dir.to_string();
        let result = notify::recommended_watcher(move |res: notify::Result<notify::Event>| match res {
            Ok(event) => {
                if matches!(event.kind, EventKind::Access(_)) {
                    return;
                }
                if event.paths.iter().any(|p| filter(p)) {
                    let _ = tx.send(Msg::Changed(owned.clone(), source));
                }
            }
            Err(e) => log::warn!(target: "repo", "{} watcher error for {owned}: {e}", source.as_str()),
        });
        match result {
            Ok(w) => Some(w),
            Err(e) => {
                log::warn!(target: "repo", "{} watcher unavailable for {dir}: {e}", source.as_str());
                None
            }
        }
    }

    /// Starts watching an opened repo (no-op when already watched).
    pub fn watch(&self, dir: &str, worktree_enabled: bool) {
        if self.lock().contains_key(dir) {
            return;
        }
        let git_dir = Path::new(dir).join(".git");
        if !git_dir.is_dir() {
            return;
        }
        let mut watch = RepoWatch::default();
        let git_root = git_dir.clone();
        let git_root_canon = git_dir.canonicalize().unwrap_or_else(|_| git_dir.clone());
        let app = self.app.clone();
        let owned = dir.to_string();
        if let Some(mut w) = self.make_watcher(dir, Source::Git, move |p| {
            // Only direct children of .git count here (the refs watcher covers refs/).
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let direct_child = [&git_root, &git_root_canon].iter().any(|root| p.parent() == Some(root.as_path()));
            let counts = direct_child && !ignored_git_entry(name);
            // Remotes live in `.git/config` — drop the cached answer so the next refresh re-reads it.
            if counts && name == "config" {
                app.state::<AppState>().ref_caches.forget_remote(&owned);
            }
            counts
        }) {
            match w.watch(&git_dir, RecursiveMode::NonRecursive) {
                Ok(()) => watch.git.push(w),
                Err(e) => log::warn!(target: "repo", "git watcher failed for {dir}: {e}"),
            }
        }
        if let Some(mut w) = self.make_watcher(dir, Source::Git, |_| true) {
            match w.watch(&git_dir.join("refs"), RecursiveMode::Recursive) {
                Ok(()) => watch.git.push(w),
                Err(e) => log::warn!(target: "repo", "refs watcher failed for {dir}: {e}"),
            }
        }
        if worktree_enabled {
            watch.worktree = self.worktree_watcher(dir);
        }
        self.lock().insert(dir.to_string(), watch);
    }

    fn worktree_watcher(&self, dir: &str) -> Option<RecommendedWatcher> {
        let root = PathBuf::from(dir);
        let roots = vec![root.clone(), root.canonicalize().unwrap_or_else(|_| root.clone())];
        let mut w = self.make_watcher(dir, Source::Worktree, move |p| !under_root_git(&roots, p))?;
        match w.watch(&root, RecursiveMode::Recursive) {
            Ok(()) => Some(w),
            Err(e) => {
                log::warn!(target: "repo", "worktree watcher unavailable for {dir}: {e}");
                None
            }
        }
    }

    pub fn unwatch(&self, dir: &str) {
        self.lock().remove(dir);
        let _ = self.tx.send(Msg::Drop(dir.to_string(), None));
    }

    /// Settings toggle: starts/stops the worktree watcher of every watched repo; `.git` watchers are untouched.
    pub fn set_worktree_enabled(&self, enabled: bool) {
        let dirs: Vec<String> = self.lock().keys().cloned().collect();
        for dir in dirs {
            let next = if enabled {
                if self.lock().get(&dir).is_some_and(|w| w.worktree.is_some()) {
                    continue;
                }
                self.worktree_watcher(&dir)
            } else {
                let _ = self.tx.send(Msg::Drop(dir.clone(), Some(Source::Worktree)));
                None
            };
            if let Some(watch) = self.lock().get_mut(&dir) {
                watch.worktree = next;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_entry_filter_matches_electron() {
        for name in ["index", "HEAD.lock", "FETCH_HEAD", ""] {
            assert!(ignored_git_entry(name), "{name}");
        }
        for name in ["HEAD", "ORIG_HEAD", "packed-refs", "config", "MERGE_HEAD"] {
            assert!(!ignored_git_entry(name), "{name}");
        }
    }

    #[test]
    fn worktree_filter_skips_only_the_root_git() {
        let roots = vec![PathBuf::from("/r")];
        assert!(under_root_git(&roots, Path::new("/r/.git/index")));
        assert!(under_root_git(&roots, Path::new("/r/.git")));
        assert!(!under_root_git(&roots, Path::new("/r/src/index")));
        assert!(!under_root_git(&roots, Path::new("/r/vendor/.github/x")));
        assert!(
            !under_root_git(&roots, Path::new("/r/sub/.git/HEAD")),
            "nested repos are worktree content"
        );
    }
}
