//! Open repositories and the active one — the mirror of `repoInstances` / `activeRepoPath` in `src/main/git/state.ts`.
//!
//! Lookups never hold the lock across an `await`: callers resolve a path, release the lock, then run git.

use std::sync::Mutex;

#[derive(Default)]
struct Inner {
    /// Open repo paths in open order (the active-repo fallback after a close picks the first one, like the Electron `Map`).
    open: Vec<String>,
    active: Option<String>,
}

#[derive(Default)]
pub struct Repos(Mutex<Inner>);

impl Repos {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// `getRepo()` — the active repo, or the same error text the Electron build returns.
    pub fn active(&self) -> Result<String, String> {
        self.lock()
            .active
            .clone()
            .ok_or_else(|| "No repository opened".to_string())
    }

    pub fn active_opt(&self) -> Option<String> {
        self.lock().active.clone()
    }

    /// `getRepoFor(dir)` — a specific open repo, independent of the active one.
    pub fn require(&self, dir: &str) -> Result<String, String> {
        if dir.is_empty() {
            return Err("A repository path is required".into());
        }
        if self.lock().open.iter().any(|p| p == dir) {
            Ok(dir.to_string())
        } else {
            Err(format!("Repository \"{dir}\" is not open"))
        }
    }

    /// `dir` when given (repo-pinned flows), else the active repo.
    pub fn resolve(&self, dir: Option<&str>) -> Result<String, String> {
        match dir {
            Some(d) if !d.is_empty() => self.require(d),
            _ => self.active(),
        }
    }

    pub fn any_open(&self) -> bool {
        self.lock().active.is_some()
    }

    /// Registers `dir` (if new) and makes it active. Returns `(was_already_open, previous_active)` for rollback.
    pub fn begin_open(&self, dir: &str) -> (bool, Option<String>) {
        let mut inner = self.lock();
        let reopened = inner.open.iter().any(|p| p == dir);
        if !reopened {
            inner.open.push(dir.to_string());
        }
        let prev = inner.active.replace(dir.to_string());
        (reopened, prev)
    }

    /// Undoes `begin_open` after a failed open.
    pub fn rollback_open(&self, dir: &str, reopened: bool, prev_active: Option<String>) {
        let mut inner = self.lock();
        if !reopened {
            inner.open.retain(|p| p != dir);
        }
        inner.active = prev_active;
    }

    pub fn set_active(&self, dir: &str) -> Result<(), String> {
        let mut inner = self.lock();
        if !inner.open.iter().any(|p| p == dir) {
            return Err(format!("Repository \"{dir}\" is not open"));
        }
        inner.active = Some(dir.to_string());
        Ok(())
    }

    /// Removes `dir`; when it was active, the first remaining repo becomes active. Returns the new active repo.
    pub fn close(&self, dir: &str) -> Option<String> {
        let mut inner = self.lock();
        inner.open.retain(|p| p != dir);
        if inner.active.as_deref() == Some(dir) {
            inner.active = inner.open.first().cloned();
        }
        inner.active.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_close_and_fallback() {
        let repos = Repos::default();
        assert_eq!(repos.active().unwrap_err(), "No repository opened");
        repos.begin_open("/a");
        repos.begin_open("/b");
        assert_eq!(repos.active().unwrap(), "/b");
        assert_eq!(repos.close("/b"), Some("/a".into()));
        assert_eq!(
            repos.require("/b").unwrap_err(),
            "Repository \"/b\" is not open"
        );
        assert_eq!(repos.close("/a"), None);
        assert!(!repos.any_open());
    }

    #[test]
    fn rollback_restores_previous_active() {
        let repos = Repos::default();
        repos.begin_open("/a");
        let (reopened, prev) = repos.begin_open("/bad");
        repos.rollback_open("/bad", reopened, prev);
        assert_eq!(repos.active().unwrap(), "/a");
        assert!(repos.require("/bad").is_err());
    }
}
