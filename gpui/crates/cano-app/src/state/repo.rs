//! Repository tabs and loading — the GPUI mirror of the opening/closing half of `stores/repo.ts`
//! (the graph/changes loading performance rules land in Phase 2/3 with their views).
//!
//! The store owns the `cano-core` `AppState` (repo registry, caches, undo journal) that both the Tauri shell's
//! IPC layer and this app drive. Async work runs on the shared tokio runtime via `runtime::core_task`; this
//! struct only holds the tab/session state the views render.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use cano_core::git::diff::CommitDetails;
use cano_core::git::log::{CommitNode, assign_lanes};
use cano_core::git::refs::{BranchList, StashEntry, TagRef};
use cano_core::git::runner::is_repo;
use cano_core::git::status::{RepoStatus, status_for};
use cano_core::state::AppState as CoreState;
use cano_core::watcher::{RepoWatcher, WatchEvent};
use futures::channel::mpsc::UnboundedSender;

use gpui::Context;

use crate::runtime;
use crate::state::workspace::WorkspaceSession;

#[derive(Debug, Clone)]
pub struct RepoTab {
    pub path: String,
    pub name: String,
    pub branch: String,
    pub status: Option<Arc<RepoStatus>>,
}

impl RepoTab {
    fn from_status(status: &RepoStatus) -> RepoTab {
        RepoTab {
            path: status.path.clone(),
            name: status.name.clone(),
            branch: status.branch.clone(),
            status: Some(Arc::new(status.clone())),
        }
    }
}

/// Graph page size (`PAGE_SIZE` in `stores/repo.ts`).
pub const PAGE_SIZE: usize = 500;
/// Commit-details MRU bound (hash-named content is immutable, so caching is safe).
pub const DETAILS_CACHE_MAX: usize = 30;

/// Commit graph state for the active repo (Phase 2). Large payloads are replaced wholesale as `Arc`s,
/// mirroring the Vue store's `markRaw`/`shallowRef` rule: never mutate a commits array in place.
#[derive(Default)]
pub struct GraphData {
    pub commits: Arc<[CommitNode]>,
    /// Per-commit lowercase search haystacks, rebuilt only when the log array is replaced.
    pub haystacks: Arc<[String]>,
    pub has_more: bool,
    pub loading_log: bool,
    /// Repo path `commits` belongs to (the log is only ever for the active repo).
    pub log_for_path: Option<String>,
    pub solo_branch: Option<String>,
    pub selected_hash: Option<String>,
    /// MRU-first (newest at index 0).
    pub details_cache: Vec<(String, Arc<CommitDetails>)>,
    pub details_loading_for: Option<String>,
    pub details_pending: Option<String>,
}

impl GraphData {
    fn set_commits(&mut self, commits: Vec<CommitNode>) {
        self.haystacks = Arc::from(
            commits
                .iter()
                .map(|c| format!("{} {} {} {}", c.subject, c.author, c.hash, c.refs.join(" ")).to_lowercase())
                .collect::<Vec<_>>(),
        );
        self.commits = Arc::from(commits);
    }
}

/// Sidebar ref data for the active repo (Phase 5): branches/tags/stashes + remote presence,
/// loaded together on open/switch/watcher refresh; remote tags are network-bound and load
/// in the background once per repo per session (stores/AGENTS.md rule).
#[derive(Default)]
pub struct RefsData {
    pub branches: Option<Arc<BranchList>>,
    pub tags: Arc<[TagRef]>,
    pub stashes: Arc<[StashEntry]>,
    pub has_remote: bool,
    pub remote_tags: Arc<[String]>,
    pub loading_remote_tags: bool,
}

pub struct RepoStore {
    pub core: Arc<CoreState>,
    pub tabs: Vec<RepoTab>,
    pub active: Option<usize>,
    pub loading: bool,
    pub graph: GraphData,
    watcher: Option<Arc<RepoWatcher>>,
    pub refs: RefsData,
    /// Bumped on every applied status; the sidebar reloads refs when it moves.
    pub refs_version: u64,
    refs_loaded_version: u64,
    pub refs_for: Option<String>,
    refs_solo_for: Option<Option<String>>,
    refs_seq: u64,
    remote_tags_seq: u64,
    remote_tags_checked: HashSet<String>,
    /// Files touched by the solo branch's commits (Focus dimming); None = no dimming.
    pub solo_files: Option<Arc<HashSet<String>>>,
}

impl RepoStore {
    /// Creates the store and its repo watcher; debounced watcher events are forwarded to `events`
    /// (the root view turns them into entity updates — the thread-safe hop the watcher needs).
    pub fn new(core: Arc<CoreState>, events: UnboundedSender<WatchEvent>) -> RepoStore {
        let core_for_config = core.clone();
        let watcher = Arc::new(RepoWatcher::new(
            Arc::new(move |event: WatchEvent| {
                let _ = events.unbounded_send(event);
            }),
            Arc::new(move |dir: &str| {
                core_for_config.ref_caches.forget_remote(dir);
            }),
        ));
        RepoStore {
            core,
            tabs: Vec::new(),
            active: None,
            loading: false,
            graph: GraphData::default(),
            watcher: Some(watcher),
            refs: RefsData::default(),
            refs_version: 0,
            refs_loaded_version: 0,
            refs_for: None,
            refs_solo_for: None,
            refs_seq: 0,
            remote_tags_seq: 0,
            remote_tags_checked: HashSet::new(),
            solo_files: None,
        }
    }

    pub fn active_tab(&self) -> Option<&RepoTab> {
        self.active.and_then(|i| self.tabs.get(i))
    }

    pub fn active_path(&self) -> Option<String> {
        self.active_tab().map(|t| t.path.clone())
    }

    pub fn session(&self) -> WorkspaceSession {
        WorkspaceSession {
            paths: self.tabs.iter().map(|t| t.path.clone()).collect(),
            active: self.active.unwrap_or(0),
        }
    }

    /// Restores a workspace session's tabs (statuses load right after via `open_on_core` per path).
    pub fn restore_session(&mut self, session: &WorkspaceSession) {
        self.tabs = session
            .paths
            .iter()
            .map(|p| RepoTab {
                path: p.clone(),
                name: Path::new(p)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| p.clone()),
                branch: String::new(),
                status: None,
            })
            .collect();
        self.active = if self.tabs.is_empty() {
            None
        } else {
            Some(session.active.min(self.tabs.len() - 1))
        };
        // Register without a status spawn yet; `watch` itself ignores folders that are not repos.
        let paths: Vec<String> = self.tabs.iter().map(|t| t.path.clone()).collect();
        for dir in paths {
            self.core.repos.begin_open(&dir);
            self.watch_repo(&dir);
        }
        if let Some(tab) = self.active_tab() {
            let _ = self.core.repos.set_active(&tab.path.clone());
        }
    }

    /// Opens (or reopens) a repo on the core side: one status spawn doubles as the is-repo check, with
    /// rollback on failure — the same flow as `open_repo` in `src-tauri/src/ipc/repo.rs`.
    /// The error string for a non-repo folder matches Electron's (`"dir" is not a git repository`).
    pub async fn open_on_core(core: Arc<CoreState>, dir: String) -> Result<RepoStatus, String> {
        let (reopened, prev_active) = core.repos.begin_open(&dir);
        match status_for(&dir).await {
            Ok(status) => {
                if !reopened && core.status_accelerators() {
                    let owned = dir.clone();
                    tokio::spawn(async move {
                        let _ = cano_core::git::runner::git(
                            Path::new(&owned),
                            &["config", "core.fsmonitor", "true"],
                        )
                        .await;
                        let _ = cano_core::git::runner::git(
                            Path::new(&owned),
                            &["config", "core.untrackedCache", "true"],
                        )
                        .await;
                    });
                }
                log::info!(target: "repo", "{} {dir}", if reopened { "reopen" } else { "open" });
                Ok(status)
            }
            Err(error) => {
                core.repos.rollback_open(&dir, reopened, prev_active);
                if is_repo(Path::new(&dir)).await {
                    Err(error)
                } else {
                    Err(format!("\"{dir}\" is not a git repository"))
                }
            }
        }
    }

    /// Folds a successful open into the tab list (upsert + activate + watch).
    pub fn apply_opened(&mut self, status: RepoStatus) {
        let path = status.path.clone();
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.path == path) {
            tab.name = status.name.clone();
            tab.branch = status.branch.clone();
            tab.status = Some(Arc::new(status));
        } else {
            self.tabs.push(RepoTab::from_status(&status));
        }
        self.active = self.tabs.iter().position(|t| t.path == path);
        self.loading = false;
        self.watch_repo(&path);
    }

    /// Like `apply_opened` but does not change the active tab (session restore opens several repos
    /// concurrently; the saved active index is applied once they all landed).
    pub fn apply_opened_inactive(&mut self, status: RepoStatus) {
        let path = status.path.clone();
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.path == path) {
            tab.name = status.name.clone();
            tab.branch = status.branch.clone();
            tab.status = Some(Arc::new(status));
        } else {
            self.tabs.push(RepoTab::from_status(&status));
        }
        self.loading = false;
        self.watch_repo(&path);
    }

    pub fn apply_status(&mut self, status: RepoStatus) {
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.path == status.path) {
            tab.name = status.name.clone();
            tab.branch = status.branch.clone();
            tab.status = Some(Arc::new(status));
        }
        self.refs_version += 1;
    }

    pub fn watch_repo(&self, dir: &str) {
        if let Some(watcher) = &self.watcher {
            watcher.watch(dir, self.core.worktree_watcher());
        }
    }

    pub fn set_worktree_watcher(&self, enabled: bool) {
        if let Some(watcher) = &self.watcher {
            watcher.set_worktree_enabled(enabled);
        }
    }

    pub fn select_tab(&mut self, index: usize) {
        if let Some(tab) = self.tabs.get(index) {
            let path = tab.path.clone();
            let _ = self.core.repos.set_active(&path);
            self.active = Some(index);
        }
    }

    /// Closes a repo tab on the core side (registry, undo journal, remote cache, rebase entries, watcher) —
    /// mirrors the `repo:close` IPC slice. Terminal shells are killed by the caller (Phase 6).
    pub fn close_path(&mut self, dir: &str) {
        self.core.repos.close(dir);
        if let Some(watcher) = &self.watcher {
            watcher.unwatch(dir);
        }
        self.core.undo.forget(dir);
        self.core.ref_caches.forget_remote(dir);
        self.core.rebases.drop_entry(dir);
        let closed_index = self.tabs.iter().position(|t| t.path == dir);
        self.tabs.retain(|t| t.path != dir);
        self.active = match (closed_index, self.active) {
            (Some(closed), Some(active)) if closed < active => Some(active - 1),
            (Some(closed), Some(active)) if closed == active => {
                if self.tabs.is_empty() {
                    None
                } else {
                    Some(closed.min(self.tabs.len() - 1))
                }
            }
            (_, active) => active,
        };
        if let Some(tab) = self.active_tab() {
            let _ = self.core.repos.set_active(&tab.path.clone());
        }
    }
}

impl RepoStore {
    /// First-page log load on the core (solo when set). `get_log` assigns lanes and fills the core cache.
    pub async fn load_log_on_core(
        core: Arc<CoreState>,
        dir: String,
        solo: Option<String>,
        limit: usize,
    ) -> Result<Vec<CommitNode>, String> {
        match solo {
            Some(branch) => cano_core::git::log::get_solo_log(&dir, &branch, 0, limit).await,
            None => cano_core::git::log::get_log(&dir, limit, &core.log_cache).await,
        }
    }

    /// One more page (the caller re-runs `assign_lanes` over the whole list after appending,
    /// exactly like the renderer re-running `assignLanes`).
    pub async fn load_log_page_on_core(
        dir: String,
        solo: Option<String>,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<CommitNode>, String> {
        match solo {
            Some(branch) => cano_core::git::log::get_solo_log(&dir, &branch, offset, limit).await,
            None => cano_core::git::log::get_log_page(&dir, offset, limit).await,
        }
    }

    /// Clears graph state (repo switch: the previous repo's commits must not show under the new tab).
    pub fn reset_graph(&mut self) {
        self.graph = GraphData { solo_branch: self.graph.solo_branch.take(), ..GraphData::default() };
    }

    /// Replaces the log from a refresh. Returns false when nothing changed (`sameLog`: same hashes and
    /// refs in the same order — the existing `Arc` and its lanes are kept so the graph doesn't rebuild).
    pub fn apply_log_refresh(&mut self, path: String, commits: Vec<CommitNode>, has_more: bool) -> bool {
        self.graph.loading_log = false;
        let same = self.graph.log_for_path.as_deref() == Some(path.as_str())
            && self.graph.commits.len() == commits.len()
            && self
                .graph
                .commits
                .iter()
                .zip(commits.iter())
                .all(|(a, b)| a.hash == b.hash && a.refs == b.refs);
        if same {
            return false;
        }
        self.graph.log_for_path = Some(path);
        self.graph.has_more = has_more;
        self.graph.set_commits(commits);
        true
    }

    /// Appends one page and re-assigns lanes over the whole list. Returns the number appended.
    pub fn append_log_page(&mut self, page: Vec<CommitNode>) -> usize {
        self.graph.loading_log = false;
        let appended = page.len();
        if appended == 0 {
            self.graph.has_more = false;
            return 0;
        }
        let mut all: Vec<CommitNode> = self.graph.commits.iter().cloned().collect();
        all.extend(page);
        assign_lanes(&mut all);
        self.graph.has_more = appended >= PAGE_SIZE;
        self.graph.set_commits(all);
        appended
    }

    /// Indexes of commits matching `query` (empty query = all), over the prebuilt haystacks.
    pub fn filtered_indices(&self, query: &str) -> Vec<usize> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return (0..self.graph.commits.len()).collect();
        }
        self.graph
            .haystacks
            .iter()
            .enumerate()
            .filter(|(_, haystack)| haystack.contains(&query))
            .map(|(idx, _)| idx)
            .collect()
    }

    pub fn details_cached(&self, hash: &str) -> Option<Arc<CommitDetails>> {
        self.graph.details_cache.iter().find(|(h, _)| h == hash).map(|(_, d)| d.clone())
    }

    pub fn cache_details(&mut self, hash: String, details: CommitDetails) {
        self.graph.details_cache.retain(|(h, _)| h != &hash);
        self.graph.details_cache.insert(0, (hash, Arc::new(details)));
        self.graph.details_cache.truncate(DETAILS_CACHE_MAX);
    }

    pub fn set_solo(&mut self, branch: Option<String>) {
        self.graph.solo_branch = branch;
        self.graph.selected_hash = None;
        self.graph.details_pending = None;
    }

    /// True when the sidebar refs need a (re)load for the active repo.
    pub fn refs_stale(&self) -> bool {
        let Some(dir) = self.active_path() else { return false };
        self.refs_for.as_deref() != Some(dir.as_str())
            || self.refs_loaded_version != self.refs_version
            || self.refs_solo_for != Some(self.graph.solo_branch.clone())
            || self.refs.branches.is_none()
    }

    /// Loads sidebar refs for the active repo when stale (path changed, a status landed
    /// since the last load, or solo changed). Remote tags load separately in the background,
    /// once per repo per session — a tab switch paints the remembered list (stores rule).
    pub fn ensure_refs(&mut self, cx: &mut Context<Self>, auth: cano_core::git::remotes::AuthEnv) {
        let Some(dir) = self.active_path() else { return };
        let solo = self.graph.solo_branch.clone();
        let fresh = self.refs_for.as_deref() == Some(dir.as_str())
            && self.refs_loaded_version == self.refs_version
            && self.refs_solo_for == Some(solo.clone())
            && self.refs.branches.is_some();
        if fresh {
            return;
        }
        self.refs_seq += 1;
        let seq = self.refs_seq;
        let version = self.refs_version;
        self.refs_for = Some(dir.clone());
        let core = self.core.clone();
        let task_dir = dir.clone();
        let task_solo = solo.clone();
        let rx = runtime::core_task(async move {
            let branches = cano_core::git::refs::list_branches(&task_dir, &core.ref_caches).await;
            let tags = cano_core::git::refs::list_tags(&task_dir).await;
            let stashes = cano_core::git::refs::list_stashes(&task_dir).await;
            let has_remote = cano_core::git::refs::has_remote(&task_dir, &core.ref_caches).await;
            let solo_files = match &task_solo {
                Some(branch) => cano_core::git::branches::solo_files(&task_dir, branch, 500)
                    .await
                    .ok()
                    .filter(|files| !files.is_empty())
                    .map(|files| Arc::new(files.into_iter().collect::<HashSet<_>>())),
                None => None,
            };
            Ok::<_, String>((branches, tags, stashes, has_remote, solo_files))
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |store, cx| {
                if store.refs_seq != seq || store.active_path().as_deref() != Some(dir.as_str()) {
                    return;
                }
                if let Ok(Ok((branches, tags, stashes, has_remote, solo_files))) = result {
                    if let Ok(list) = branches {
                        store.refs.branches = Some(Arc::new(list));
                    }
                    if let Ok(tags) = tags {
                        store.refs.tags = Arc::from(tags);
                    }
                    if let Ok(stashes) = stashes {
                        store.refs.stashes = Arc::from(stashes);
                    }
                    if let Ok(has_remote) = has_remote {
                        store.refs.has_remote = has_remote;
                    }
                    store.solo_files = solo_files;
                    store.refs_loaded_version = version;
                    store.refs_solo_for = Some(solo);
                }
                cx.notify();
            });
        })
        .detach();
        self.ensure_remote_tags(cx, auth, false);
    }

    /// Background `ls-remote` tag check. `force` rechecks (fetch/pull/tag actions/refresh button);
    /// otherwise it runs once per repo per session and the remembered list paints on switches.
    pub fn ensure_remote_tags(
        &mut self,
        cx: &mut Context<Self>,
        auth: cano_core::git::remotes::AuthEnv,
        force: bool,
    ) {
        let Some(dir) = self.active_path() else { return };
        if !force && self.remote_tags_checked.contains(&dir) {
            return;
        }
        self.remote_tags_checked.insert(dir.clone());
        self.remote_tags_seq += 1;
        let seq = self.remote_tags_seq;
        self.refs.loading_remote_tags = true;
        let task_dir = dir.clone();
        let rx = runtime::core_task(async move {
            Ok::<_, String>(cano_core::git::remotes::remote_tags(&task_dir, &auth).await)
        });
        cx.spawn(async move |this, cx| {
            let tags = rx.await;
            let _ = this.update(cx, |store, cx| {
                if store.remote_tags_seq != seq {
                    return;
                }
                store.refs.loading_remote_tags = false;
                if store.active_path().as_deref() == Some(dir.as_str())
                    && let Ok(Ok(tags)) = tags
                {
                    store.refs.remote_tags = Arc::from(tags);
                }
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(hash: &str, parents: &[&str]) -> CommitNode {
        CommitNode {
            hash: hash.into(),
            short_hash: hash.into(),
            parents: parents.iter().map(|p| p.to_string()).collect(),
            author: "Åsa".into(),
            author_email: None,
            date: String::new(),
            subject: format!("Subject {hash}"),
            has_body: None,
            refs: vec!["main".into()],
            lane: 0,
        }
    }

    #[test]
    fn same_log_keeps_the_existing_arc() {
        let core = Arc::new(CoreState::default());
        let (tx, _rx) = futures::channel::mpsc::unbounded();
        let mut store = RepoStore::new(core, tx);
        let first = vec![node("a1", &[]), node("b2", &["a1"])];
        assert!(store.apply_log_refresh("/r".into(), first.clone(), false));
        let arc1 = store.graph.commits.clone();
        assert!(!store.apply_log_refresh("/r".into(), first, false), "unchanged log is a no-op");
        assert!(Arc::ptr_eq(&arc1, &store.graph.commits), "sameLog keeps the existing array");
    }

    #[test]
    fn append_reassigns_lanes_and_search_uses_haystacks() {
        let core = Arc::new(CoreState::default());
        let (tx, _rx) = futures::channel::mpsc::unbounded();
        let mut store = RepoStore::new(core, tx);
        store.apply_log_refresh("/r".into(), vec![node("m1", &["a1", "b1"])], true);
        let appended = store.append_log_page(vec![node("a1", &["c1"]), node("b1", &["c1"]), node("c1", &[])]);
        assert_eq!(appended, 3);
        let lanes: Vec<usize> = store.graph.commits.iter().map(|c| c.lane).collect();
        assert_eq!(lanes, vec![0, 0, 1, 0], "appended page re-runs assignLanes over the whole list");
        assert_eq!(store.filtered_indices("subject b1"), vec![2]);
        assert_eq!(store.filtered_indices("ÅSA"), vec![0, 1, 2, 3], "query is lowercased like the Vue store");
        assert_eq!(store.filtered_indices("").len(), 4);
    }
}
