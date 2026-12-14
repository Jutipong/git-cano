//! Process-wide state managed by Tauri (`app.manage`) — what the Electron build keeps in module globals.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::ai::AiCalls;
use crate::git::commits::UndoJournal;
use crate::git::log::LogCache;
use crate::git::merge::InteractiveRebases;
use crate::git::refs::RefCaches;
use crate::git::registry::Repos;

#[derive(Default)]
pub struct AppState {
    pub repos: Repos,
    pub log_cache: LogCache,
    pub ref_caches: RefCaches,
    pub undo: UndoJournal,
    pub rebases: InteractiveRebases,
    pub ai_calls: AiCalls,
    status_accelerators: AtomicBool,
    worktree_watcher: AtomicBool,
}

impl AppState {
    pub fn status_accelerators(&self) -> bool {
        self.status_accelerators.load(Ordering::Relaxed)
    }

    /// Windows-only (`setStatusAccelerators`): a persisted `true` never takes effect elsewhere.
    pub fn set_status_accelerators(&self, enabled: bool) {
        self.status_accelerators
            .store(enabled && cfg!(windows), Ordering::Relaxed);
    }

    pub fn worktree_watcher(&self) -> bool {
        self.worktree_watcher.load(Ordering::Relaxed)
    }

    pub fn set_worktree_watcher(&self, enabled: bool) {
        self.worktree_watcher.store(enabled, Ordering::Relaxed);
    }
}
