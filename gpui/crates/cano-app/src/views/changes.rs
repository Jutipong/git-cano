//! Right-hand Changes panel.
//!
//! Two modes, mirroring `FilePanel.vue`: commit mode when a graph commit is selected (its message +
//! changed files, read-only), and working-tree mode otherwise — conflicted/staged/unstaged(+untracked)
//! groups over the active repo's status, tree or flat filing, an ignored-files box, the commit box with
//! its subject counter, and the AI commit-message group (Generate / Auto Commit / Auto Commit & Push).
//! File clicks open the Phase 4 diff view; right-click opens the file context menu (Phase 5),
//! conflicted rows open the ConflictView, and a merge/rebase/cherry-pick in progress shows
//! Continue/Abort in the header.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::*;
use gpui::{
    AnyElement, ClickEvent, Context, Div, Entity, Hsla, IntoElement, KeyDownEvent, MouseButton,
    Render, SharedString, Window, div, px,
};

use cano_core::ai::AiConfig;
use cano_core::git::changes::{stage, stage_all, unstage, unstage_all};
use cano_core::git::commits::commit_message;
use cano_core::git::diff::CommitDetails;
use cano_core::git::files::{list_files, list_ignored, list_ignored_folder};
use cano_core::git::refs::repo_state;
use cano_core::git::status::{FileEntry, status_for};
use cano_core::state::AppState as CoreState;

use crate::graph::format::format_commit_date;
use crate::runtime;
use crate::state::feedback::{ConfirmAction, Feedback, ToastKind};
use crate::state::repo::RepoStore;
use crate::state::ui::UiSettings;
use crate::theme::{self, Theme};
use crate::ui::icon::icon;
use crate::ui::menu::{ContextMenu, MenuEntry, MenuHeader, MenuItem, MenuState, MenuTone};
use crate::ui::text_input::TextInput;
use crate::views::blame::{BlameModal, BlameRequest};
use crate::views::conflict::{ConflictRequest, ConflictView};
use crate::views::diff::{DiffSource, is_browser_path, is_previewable_path};
use crate::views::graph::GraphView;
use crate::views::history::{FileHistoryModal, HistoryRequest};
use crate::views::preview::{FilePreview, PreviewRequest};

// ---------------------------------------------------------------------------
// Pure grouping / tree helpers (ports of FilePanel.vue + utils/fileTree.ts)
// ---------------------------------------------------------------------------

/// Conflicted per `utils/status.ts`: XY in {DD, AU, UD, UA, DU, AA, UU}.
fn is_conflicted(staged: &str, unstaged: &str) -> bool {
    matches!(
        format!("{staged}{unstaged}").as_str(),
        "DD" | "AU" | "UD" | "UA" | "DU" | "AA" | "UU"
    )
}

#[derive(Default)]
struct WorkdirGroups {
    conflicted: Vec<FileEntry>,
    staged: Vec<FileEntry>,
    /// Tracked unstaged only (Vue's `unstaged` computed).
    unstaged: Vec<FileEntry>,
    untracked: Vec<FileEntry>,
}

/// The grouping of `FilePanel.vue:92-105,198` — note a file carrying both a staged and an unstaged
/// change (MM) lands in Staged only; unstaging it reveals the unstaged side.
fn group_files(files: &[FileEntry]) -> WorkdirGroups {
    let mut groups = WorkdirGroups::default();
    for file in files {
        let untracked = file.unstaged == "?";
        if is_conflicted(&file.staged, &file.unstaged) {
            groups.conflicted.push(file.clone());
        } else if untracked {
            groups.untracked.push(file.clone());
        } else if file.staged != " " && !file.staged.is_empty() {
            groups.staged.push(file.clone());
        } else {
            groups.unstaged.push(file.clone());
        }
    }
    groups
}

#[derive(Debug, Clone, PartialEq)]
struct FileNode {
    name: String,
    path: String,
    is_dir: bool,
    children: Vec<FileNode>,
}

/// Port of `buildTree` (fileTree.ts): folders first (case-insensitive), recursive; a trailing slash
/// marks a folder listed as one entry, which stays a leaf.
fn build_tree(paths: &[String]) -> Vec<FileNode> {
    fn sort_nodes(nodes: &mut [FileNode]) {
        nodes.sort_by(|a, b| {
            let a_folder = a.is_dir || a.path.ends_with('/');
            let b_folder = b.is_dir || b.path.ends_with('/');
            b_folder.cmp(&a_folder).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        for node in nodes.iter_mut() {
            if node.is_dir {
                sort_nodes(&mut node.children);
            }
        }
    }
    let mut root: Vec<FileNode> = Vec::new();
    for path in paths {
        if path.contains(" → ") {
            root.push(FileNode {
                name: path.clone(),
                path: path.clone(),
                is_dir: false,
                children: Vec::new(),
            });
            continue;
        }
        let trimmed = path.strip_suffix('/').unwrap_or(path);
        let parts: Vec<&str> = trimmed.split('/').collect();
        let mut level = &mut root;
        for (i, part) in parts.iter().enumerate() {
            let dir_path = parts[..=i].join("/");
            if i < parts.len() - 1 {
                let pos = match level.iter().position(|c| c.is_dir && c.path == dir_path) {
                    Some(pos) => pos,
                    None => {
                        level.push(FileNode {
                            name: part.to_string(),
                            path: dir_path,
                            is_dir: true,
                            children: Vec::new(),
                        });
                        level.len() - 1
                    }
                };
                level = &mut level[pos].children;
            } else {
                let name = if path.ends_with('/') {
                    format!("{part}/")
                } else {
                    (*part).to_string()
                };
                level.push(FileNode {
                    name,
                    path: path.clone(),
                    is_dir: false,
                    children: Vec::new(),
                });
            }
        }
    }
    sort_nodes(&mut root);
    root
}

#[derive(Debug, Clone, PartialEq)]
struct FlatRow {
    is_dir: bool,
    name: String,
    path: String,
    depth: usize,
    count: usize,
}

fn count_files(node: &FileNode) -> usize {
    node.children.iter().map(|c| if c.is_dir { count_files(c) } else { 1 }).sum()
}

/// Port of `flattenTree`; collapsed keys are `"group:path"` so the changed groups fold independently
/// of the all-files view (FilePanel's two fold sets).
fn flatten_tree(nodes: &[FileNode], collapsed: &HashSet<String>, group: &str, depth: usize, out: &mut Vec<FlatRow>) {
    for node in nodes {
        if node.is_dir {
            out.push(FlatRow {
                is_dir: true,
                name: node.name.clone(),
                path: node.path.clone(),
                depth,
                count: count_files(node),
            });
            if !collapsed.contains(&format!("{group}:{}", node.path)) {
                flatten_tree(&node.children, collapsed, group, depth + 1, out);
            }
        } else {
            out.push(FlatRow {
                is_dir: false,
                name: node.name.clone(),
                path: node.path.clone(),
                depth,
                count: 0,
            });
        }
    }
}

fn dir_paths(nodes: &[FileNode], out: &mut Vec<String>) {
    for node in nodes {
        if node.is_dir {
            out.push(node.path.clone());
            dir_paths(&node.children, out);
        }
    }
}

/// Tree/flat rows for one group of workout paths, mirroring `makeRows`.
fn make_rows(paths: &[String], group: &str, collapsed: &HashSet<String>, flat: bool) -> Vec<FlatRow> {
    if flat {
        return paths
            .iter()
            .map(|p| FlatRow {
                is_dir: false,
                name: p.clone(),
                path: p.clone(),
                depth: 0,
                count: 0,
            })
            .collect();
    }
    let mut rows = Vec::new();
    flatten_tree(&build_tree(paths), collapsed, group, 0, &mut rows);
    rows
}

fn status_color(theme: &Theme, status: &str) -> Hsla {
    match status {
        "A" | "?" => theme.green,
        "D" | "U" => theme.red,
        // Renames and copies share the modified colour (Vue `badgeClass`).
        "M" | "R" | "C" => theme.orange,
        _ => theme.text_muted,
    }
}

fn on_accent() -> Hsla {
    theme::hsla(crate::theme::tokens::scale::ON_ACCENT)
}

/// `*.log` extension (with dot) of a repo-relative path, for the "Every *.log file" ignore rule.
fn file_extension(path: &str) -> Option<String> {
    let name = path.rsplit('/').next()?;
    let dot = name.rfind('.')?;
    if dot == 0 || dot == name.len() - 1 {
        return None;
    }
    let ext = &name[dot + 1..];
    // Extension rules only make sense for short plain extensions.
    if ext.len() > 10 || !ext.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    Some(format!(".{ext}"))
}

/// Opens a folder in the OS file manager (the menu's "Open folder").
fn open_folder_path(path: &std::path::Path) -> Result<(), String> {
    crate::views::diff::os_open(path)
}

/// Selects a file in the OS file manager (the menu's "Show in Explorer" / "Reveal in Finder").
fn reveal_path(path: &std::path::Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(format!("/select,{}", path.to_string_lossy()))
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .args(["-R", &path.to_string_lossy()])
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        match path.parent() {
            Some(parent) => crate::views::diff::os_open(parent),
            None => crate::views::diff::os_open(path),
        }
    }
}

// ---------------------------------------------------------------------------
// Panel entity
// ---------------------------------------------------------------------------

pub struct ChangesDeps {
    pub repos: Entity<RepoStore>,
    pub ui: Entity<UiSettings>,
    pub feedback: Entity<Feedback>,
    pub core: Arc<CoreState>,
    pub data_dir: PathBuf,
    pub graph: Entity<GraphView>,
    pub diff: Entity<crate::views::diff::DiffView>,
    pub preview: Entity<FilePreview>,
    pub blame: Entity<BlameModal>,
    pub history: Entity<FileHistoryModal>,
    pub conflict: Entity<ConflictView>,
    pub menu: Entity<ContextMenu>,
}

/// What clicking a file row opens (mirrors FilePanel's `select` emit: staged rows open
/// the staged diff, unstaged/untracked/all-files rows the workdir diff, commit rows the commit
/// diff, stash rows the stash diff, conflicted rows the ConflictView).
#[derive(Clone)]
enum RowClick {
    Workdir { staged: bool },
    Commit { hash: String },
    Stash { hash: String },
    Conflict,
}

impl RowClick {
    /// Whether the open diff (by its source) is this row's diff.
    fn shows(&self, source: &crate::views::diff::DiffSource) -> bool {
        use crate::views::diff::DiffSource;
        match (self, source) {
            (RowClick::Workdir { staged }, DiffSource::Workdir { staged: shown }) => staged == shown,
            (RowClick::Commit { hash }, DiffSource::Commit { hash: shown }) => hash == shown,
            (RowClick::Stash { hash }, DiffSource::Stash { hash: shown }) => hash == shown,
            _ => false,
        }
    }
}

/// Hover group of a file-list row; its hover reveals the row's action buttons.
const ROW_GROUP: &str = "chg-file-row";

/// Everything the file context menu needs about the row it was opened on (FileContextMenu props).
#[derive(Clone)]
struct FileMenuInfo {
    path: String,
    click: RowClick,
    directory: bool,
    deleted: bool,
    untracked: bool,
    ignored: bool,
    workdir: bool,
    rev: Option<String>,
    ignore_note: Option<String>,
    ignore_source_file: Option<String>,
}

impl FileMenuInfo {
    fn from_row(path: &str, click: RowClick, badge: &str, deleted: bool, directory: bool) -> FileMenuInfo {
        let rev = match &click {
            RowClick::Commit { hash } => Some(hash.clone()),
            RowClick::Stash { hash } => Some(hash.clone()),
            _ => None,
        };
        let workdir = matches!(click, RowClick::Workdir { .. });
        FileMenuInfo {
            path: path.to_string(),
            click,
            directory,
            deleted,
            untracked: badge == "?",
            ignored: false,
            workdir,
            rev,
            ignore_note: None,
            ignore_source_file: None,
        }
    }

    fn for_ignored(path: &str, directory: bool) -> FileMenuInfo {
        FileMenuInfo {
            path: path.to_string(),
            click: RowClick::Workdir { staged: false },
            directory,
            deleted: false,
            untracked: false,
            ignored: true,
            workdir: false,
            rev: None,
            ignore_note: None,
            ignore_source_file: None,
        }
    }
}

/// The stash being viewed in the panel (Sidebar stash-row click, Phase 5).
#[derive(Clone)]
pub struct StashView {
    pub hash: String,
    pub date: String,
    pub message: String,
    pub repo: String,
}

pub struct ChangesPanel {
    repos: Entity<RepoStore>,
    ui: Entity<UiSettings>,
    feedback: Entity<Feedback>,
    core: Arc<CoreState>,
    data_dir: PathBuf,
    graph: Entity<GraphView>,
    diff: Entity<crate::views::diff::DiffView>,
    /// File + source of the open diff: that row is drawn selected and keeps its actions visible (Vue `.file-row.selected`).
    open_file: Option<(String, crate::views::diff::DiffSource)>,
    preview: Entity<FilePreview>,
    blame: Entity<BlameModal>,
    history: Entity<FileHistoryModal>,
    conflict: Entity<ConflictView>,
    menu: Entity<ContextMenu>,
    /// Stash view (Phase 5): files of the selected stash, loaded on set.
    stash_view: Option<StashView>,
    stash_files: Arc<[cano_core::git::diff::CommitFile]>,
    stash_loading: bool,
    /// Solo dimming set (mirrored from RepoStore on each repos notify).
    solo_files: Option<Arc<HashSet<String>>>,
    /// A file menu reopen queued from an async task (ignored-by lookup): reopened in render,
    /// which owns the Window that `ContextMenu::open` needs.
    pending_menu: Option<(FileMenuInfo, f32, f32)>,
    /// Commit-mode read-only message box.
    summary: Entity<TextInput>,
    summary_for: Option<String>,
    /// Working-tree commit draft (cleared on repo switch and after a successful commit).
    message: Entity<TextInput>,
    message_for: Option<String>,
    /// Folded folders for the changed groups, keyed `"group:path"`.
    collapsed: HashSet<String>,
    /// Folded folders for the all-files view (its own set, always starts folded on entry).
    collapsed_all: HashSet<String>,
    collapse_all_pending: bool,
    show_ignored: bool,
    ignored: Arc<[String]>,
    ignored_for: Option<String>,
    ignored_loading: bool,
    /// Expanded ignored folders → their (one level) children, loaded lazily.
    ignored_children: HashMap<String, Arc<[String]>>,
    all_files: Option<Arc<[String]>>,
    all_files_for: Option<String>,
    pending: bool,
    generating: bool,
    generating_for: Option<String>,
    ai_menu_open: bool,
    ai_config: AiConfig,
}

impl ChangesPanel {
    pub fn new(cx: &mut Context<Self>, deps: ChangesDeps) -> ChangesPanel {
        let summary = cx.new(|cx| {
            let mut input = TextInput::new(cx, "No commit message", String::new(), true);
            input.read_only = true;
            input
        });
        let message = cx.new(|cx| TextInput::new(cx, "Summary of changes", String::new(), true));
        let repos = deps.repos.clone();
        cx.observe(&repos, |view, _, cx| {
            view.sync_summary(cx);
            view.sync_workdir(cx);
        })
        .detach();
        let message_obs = message.clone();
        cx.observe(&message_obs, |_, _, cx| cx.notify()).detach();
        // Re-render only when the open diff switches file, not on every diff scroll or find keystroke.
        cx.observe(&deps.diff, |view, diff, cx| {
            let shown = diff.read(cx).shown();
            if shown != view.open_file {
                view.open_file = shown;
                cx.notify();
            }
        })
        .detach();
        let ai_config = cano_core::ai::get_config(&deps.data_dir);
        ChangesPanel {
            repos: deps.repos,
            ui: deps.ui,
            feedback: deps.feedback,
            core: deps.core,
            data_dir: deps.data_dir,
            graph: deps.graph,
            diff: deps.diff,
            open_file: None,
            preview: deps.preview,
            blame: deps.blame,
            history: deps.history,
            conflict: deps.conflict,
            menu: deps.menu,
            stash_view: None,
            stash_files: Arc::from([]),
            stash_loading: false,
            solo_files: None,
            pending_menu: None,
            summary,
            summary_for: None,
            message,
            message_for: None,
            collapsed: HashSet::new(),
            collapsed_all: HashSet::new(),
            collapse_all_pending: false,
            show_ignored: false,
            ignored: Arc::from([]),
            ignored_for: None,
            ignored_loading: false,
            ignored_children: HashMap::new(),
            all_files: None,
            all_files_for: None,
            pending: false,
            generating: false,
            generating_for: None,
            ai_menu_open: false,
            ai_config,
        }
    }

    fn sync_summary(&mut self, cx: &mut Context<Self>) {
        // Selecting a commit leaves the stash view (Vue toggleStash clears the commit selection).
        if self.repos.read(cx).graph.selected_hash.is_some() && self.stash_view.is_some() {
            self.stash_view = None;
            self.stash_files = Arc::from([]);
        }
        let summary = self.summary.clone();
        if let Some(stash) = self.stash_view.clone() {
            let key = format!("stash:{}:{}", stash.repo, stash.hash);
            if self.summary_for.as_ref() != Some(&key) {
                self.summary_for = Some(key);
                summary.update(cx, |input, cx| input.set_value_programmatic(stash.message, cx));
            }
            return;
        }
        let (hash, message) = {
            let repos = self.repos.read(cx);
            let Some(hash) = repos.graph.selected_hash.clone() else {
                if self.summary_for.is_some() {
                    self.summary_for = None;
                }
                return;
            };
            {
                let message = repos.details_cached(&hash).map(|details| details.message.clone());
                (hash, message)
            }
        };
        match message {
            // Details still loading: show an empty box, and only remember a hash once its message is in, so the
            // message lands when the details arrive (remembering it here left the box empty for good).
            None => {
                if self.summary_for.take().is_some() {
                    summary.update(cx, |input, cx| input.set_value_programmatic(String::new(), cx));
                }
            }
            Some(message) => {
                if self.summary_for.as_ref() != Some(&hash) {
                    self.summary_for = Some(hash);
                    summary.update(cx, |input, cx| input.set_value_programmatic(message, cx));
                }
            }
        }
    }

    /// Repo-switch housekeeping for the workdir side: clear the draft when the active repo changes
    /// (FilePanel's `watch(repo.path)`), then kick the ignored / all-files loads the view needs.
    fn sync_workdir(&mut self, cx: &mut Context<Self>) {
        let active = self.repos.read(cx).active_path();
        self.solo_files = self.repos.read(cx).solo_files.clone();
        if let Some(stash) = &self.stash_view {
            if active.as_deref() != Some(stash.repo.as_str()) {
                self.stash_view = None;
                self.stash_files = Arc::from([]);
            }
        }
        if self.message_for != active {
            self.message_for = active.clone();
            self.ignored_children.clear();
            if active.is_some() {
                let message = self.message.clone();
                message.update(cx, |input, cx| input.set_value_programmatic(String::new(), cx));
            }
        }
        if self.show_ignored && self.ignored_for != active && !self.ignored_loading {
            self.load_ignored(cx, active.clone());
        }
        let mode_all = self.ui.read(cx).file_filter_mode == "all";
        if mode_all {
            if self.all_files_for != active {
                self.load_all_files(cx, active.clone());
            } else if self.collapse_all_pending {
                self.collapse_all_pending = false;
                if let Some(files) = &self.all_files {
                    let mut dirs = Vec::new();
                    dir_paths(&build_tree(files), &mut dirs);
                    self.collapsed_all = dirs.into_iter().map(|p| format!("all:{p}")).collect();
                }
            }
        }
    }

    fn load_ignored(&mut self, cx: &mut Context<Self>, dir: Option<String>) {
        let Some(dir) = dir else { return };
        self.ignored_loading = true;
        let task_dir = dir.clone();
        let rx = runtime::core_task(async move { list_ignored(&task_dir).await });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                view.ignored_loading = false;
                if let Ok(Ok(list)) = result {
                    view.ignored = Arc::from(list);
                    view.ignored_for = Some(dir);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn load_all_files(&mut self, cx: &mut Context<Self>, dir: Option<String>) {
        let Some(dir) = dir else { return };
        let task_dir = dir.clone();
        let rx = runtime::core_task(async move { list_files(&task_dir, None).await });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                if let Ok(Ok(list)) = result {
                    view.all_files = Some(Arc::from(list));
                    view.all_files_for = Some(dir);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn refresh_status(&self, cx: &mut Context<Self>, dir: String) {
        let task_dir = dir.clone();
        let rx = runtime::core_task(async move { status_for(&task_dir).await });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(status)) = rx.await {
                let _ = this.update(cx, |view, cx| {
                    view.repos.update(cx, |repos, _| repos.apply_status(status));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn refresh_graph(&self, cx: &mut Context<Self>) {
        let graph = self.graph.clone();
        graph.update(cx, |graph, cx| graph.refresh_log(cx));
    }

    fn set_busy(&mut self, cx: &mut Context<Self>, value: bool) {
        self.pending = value;
        self.feedback.update(cx, |feedback, _| feedback.busy = value);
    }

    /// Shared tail of the index/worktree actions: busy on, run, busy off, refresh the pinned repo's
    /// status (and its all-files list when that view is showing), toast on success when asked.
    fn run_simple<F>(&mut self, cx: &mut Context<Self>, dir: String, fut: F, done: Option<String>)
    where
        F: Future<Output = Result<(), String>> + Send + 'static,
    {
        if self.pending {
            return;
        }
        self.set_busy(cx, true);
        let rx = runtime::core_task(fut);
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                view.set_busy(cx, false);
                match &result {
                    Ok(Ok(())) => {
                        if let Some(message) = &done {
                            view.feedback.update(cx, |feedback, _| {
                                feedback.notify(message.clone(), Some(ToastKind::Success));
                            });
                        }
                    }
                    Ok(Err(e)) => {
                        view.feedback.update(cx, |feedback, _| feedback.notify_error(e.clone()));
                    }
                    Err(_) => {}
                }
                if matches!(result, Ok(Ok(()))) {
                    view.refresh_status(cx, dir.clone());
                    let mode_all = view.ui.read(cx).file_filter_mode == "all";
                    let still_active = view.repos.read(cx).active_path().as_deref() == Some(dir.as_str());
                    if mode_all && still_active {
                        view.all_files_for = None;
                        view.load_all_files(cx, Some(dir.clone()));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn active_dir(&self, cx: &Context<Self>) -> Option<String> {
        self.repos.read(cx).active_path()
    }

    fn active_status(&self, cx: &Context<Self>) -> Option<Arc<cano_core::git::status::RepoStatus>> {
        self.repos.read(cx).active_tab().and_then(|tab| tab.status.clone())
    }

    // -- stage / unstage / discard / resolve -----------------------------------------------------

    fn stage_paths(&mut self, cx: &mut Context<Self>, paths: Vec<String>) {
        let Some(dir) = self.active_dir(cx) else { return };
        self.run_simple(cx, dir.clone(), async move { stage(&dir, &paths).await }, None);
    }

    fn unstage_paths(&mut self, cx: &mut Context<Self>, paths: Vec<String>) {
        let Some(dir) = self.active_dir(cx) else { return };
        self.run_simple(cx, dir.clone(), async move { unstage(&dir, &paths).await }, None);
    }

    fn stage_all(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.active_dir(cx) else { return };
        self.run_simple(cx, dir.clone(), async move { stage_all(&dir).await }, None);
    }

    fn unstage_all(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.active_dir(cx) else { return };
        self.run_simple(cx, dir.clone(), async move { unstage_all(&dir).await }, None);
    }

    fn mark_resolved(&mut self, cx: &mut Context<Self>, paths: Vec<String>, done: String) {
        let Some(dir) = self.active_dir(cx) else { return };
        self.run_simple(
            cx,
            dir.clone(),
            async move { cano_core::git::merge::mark_resolved(&dir, &paths).await },
            Some(done),
        );
    }

    fn ask_discard(&self, cx: &mut Context<Self>, repo: String, entries: Vec<(String, bool)>, message: String, label: &str, done: &str) {
        self.feedback.update(cx, |feedback, _| {
            feedback.ask_confirm(
                message,
                label.to_string(),
                ConfirmAction::DiscardFiles {
                    repo,
                    entries,
                    done_message: done.to_string(),
                },
            )
        });
        cx.notify();
    }

    fn discard_file(&self, cx: &mut Context<Self>, file: &FileEntry) {
        let Some(dir) = self.active_dir(cx) else { return };
        let untracked = file.unstaged == "?";
        let (message, label, done) = if untracked {
            (
                format!("Delete untracked file \"{}\"?", file.path),
                "Delete file",
                "File deleted",
            )
        } else {
            (
                format!("Discard changes in \"{}\"?", file.path),
                "Discard",
                "Changes discarded",
            )
        };
        self.ask_discard(cx, dir, vec![(file.path.clone(), untracked)], message, label, done);
    }

    fn discard_dir(&self, cx: &mut Context<Self>, dir_path: &str, entries: &[FileEntry]) {
        let Some(dir) = self.active_dir(cx) else { return };
        let prefix = format!("{dir_path}/");
        let list: Vec<(String, bool)> = entries
            .iter()
            .filter(|f| f.path.starts_with(&prefix))
            .map(|f| (f.path.clone(), f.unstaged == "?"))
            .collect();
        if !list.is_empty() {
            self.ask_discard(
                cx,
                dir,
                list,
                format!("Discard all changes in folder \"{dir_path}\"?"),
                "Discard",
                "Changes discarded",
            );
        }
    }

    fn discard_all_unstaged(&self, cx: &mut Context<Self>) {
        let Some(dir) = self.active_dir(cx) else { return };
        self.feedback.update(cx, |feedback, _| {
            feedback.ask_confirm(
                "Discard all unstaged changes? Staged changes are kept.",
                "Discard all",
                ConfirmAction::DiscardAllUnstaged(dir),
            )
        });
        cx.notify();
    }

    // -- commit / amend ---------------------------------------------------------------------------

    fn staged_count(&self, cx: &Context<Self>) -> usize {
        match self.active_status(cx) {
            Some(status) => group_files(&status.files).staged.len(),
            None => 0,
        }
    }

    fn do_commit(&mut self, cx: &mut Context<Self>, push: bool) {
        if self.pending {
            return;
        }
        let Some(dir) = self.active_dir(cx) else { return };
        let text = self.message.read(cx).value().trim().to_string();
        if text.is_empty() {
            self.feedback.update(cx, |feedback, _| {
                feedback.notify("Enter a commit message first", Some(ToastKind::Warning));
            });
            return;
        }
        if self.staged_count(cx) == 0 {
            self.feedback.update(cx, |feedback, _| {
                feedback.notify("Stage changes first", Some(ToastKind::Warning));
            });
            return;
        }
        self.commit_pinned(cx, dir, text, push, false);
    }

    fn do_amend(&mut self, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        let Some(dir) = self.active_dir(cx) else { return };
        let text = self.message.read(cx).value().trim().to_string();
        if text.is_empty() {
            self.feedback.update(cx, |feedback, _| {
                feedback.notify("Enter a commit message first", Some(ToastKind::Warning));
            });
            return;
        }
        self.commit_pinned(cx, dir, text, false, true);
    }

    /// Commit (optionally push, optionally amend) against a pinned repo; mirrors FilePanel's
    /// `commitThenPush`: the draft clears only on success, a failed push still clears it and says
    /// the commit landed, and only a plain (non-push) commit offers the journal Undo. Amend is its
    /// own toast ("Commit amended", no Undo) like `amendStoppedCommit`.
    fn commit_pinned(&mut self, cx: &mut Context<Self>, dir: String, text: String, push: bool, amend: bool) {
        self.set_busy(cx, true);
        let core = self.core.clone();
        let data_dir = self.data_dir.clone();
        let task_dir = dir.clone();
        let rx = runtime::core_task(async move {
            let hash = commit_message(&task_dir, &text, amend, &core.undo).await?;
            let mut push_err: Option<String> = None;
            if push {
                let auth = cano_core::auth::auth_git_env(&data_dir);
                if let Err(e) = cano_core::git::remotes::push(&task_dir, false, &auth).await {
                    push_err = Some(e);
                }
            }
            Ok::<(String, Option<String>), String>((hash, push_err))
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                view.set_busy(cx, false);
                match &result {
                    Ok(Ok((_, push_err))) => {
                        let message = view.message.clone();
                        message.update(cx, |input, cx| input.set_value_programmatic(String::new(), cx));
                        view.refresh_status(cx, dir.clone());
                        view.refresh_graph(cx);
                        if amend {
                            view.feedback.update(cx, |feedback, _| {
                                feedback.notify("Commit amended", Some(ToastKind::Success));
                            });
                        } else if let Some(e) = push_err {
                            view.feedback.update(cx, |feedback, _| {
                                feedback.notify_error(format!("Committed, but push failed: {e}"));
                            });
                        } else if push {
                            view.feedback.update(cx, |feedback, _| {
                                feedback.notify("Committed successfully", Some(ToastKind::Success));
                            });
                        } else if let Some(preview) = view.core.undo.peek(&dir) {
                            let journal_id = preview.id;
                            view.feedback.update(cx, |feedback, _| {
                                let toast_id = feedback.notify_undoable("Committed successfully", ToastKind::Success);
                                feedback.register_undo(toast_id, dir.clone(), journal_id);
                            });
                        } else {
                            view.feedback.update(cx, |feedback, _| {
                                feedback.notify("Committed successfully", Some(ToastKind::Success));
                            });
                        }
                    }
                    Ok(Err(e)) => {
                        view.feedback.update(cx, |feedback, _| feedback.notify_error(e.clone()));
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    // -- AI commit message ------------------------------------------------------------------------

    fn ai_token(&self) -> &str {
        match self.ai_config.provider.as_str() {
            "openrouter" => &self.ai_config.openrouter.token,
            _ => &self.ai_config.opencode_go.token,
        }
    }

    fn ai_configured(&self) -> bool {
        self.ai_config.provider != "none" && !self.ai_token().trim().is_empty()
    }

    fn ai_model_label(&self) -> String {
        let cfg = if self.ai_config.provider == "openrouter" {
            &self.ai_config.openrouter
        } else {
            &self.ai_config.opencode_go
        };
        if !cfg.model_id.trim().is_empty() {
            return cfg.model_id.rsplit('/').next().unwrap_or(&cfg.model_id).to_string();
        }
        cfg.models
            .first()
            .map(|m| m.name.clone().if_empty(&m.id))
            .unwrap_or_else(|| "AI".to_string())
    }

    fn can_generate(&self, cx: &Context<Self>, in_conflict_flow: bool) -> bool {
        if self.pending || self.generating || in_conflict_flow || !self.ai_configured() {
            return false;
        }
        match self.active_status(cx) {
            Some(status) => !status.files.is_empty(),
            None => false,
        }
    }

    fn cancel_generate(&self, cx: &mut Context<Self>) {
        if let Some(key) = &self.generating_for {
            let key = key.clone();
            self.core.ai_calls.cancel(&key);
        }
        cx.notify();
    }

    /// The robot button: generate in the mode picked in `ui.aiCommitMode` (Generate Only puts the
    /// text in the box; the auto modes stage everything on the pinned repo and commit from there).
    /// Switching repos mid-generation discards the result instead of committing to the wrong repo.
    fn generate(&mut self, cx: &mut Context<Self>) {
        let mode = self.ui.read(cx).ai_commit_mode.clone();
        self.generate_with_mode(cx, mode);
    }

    /// Palette AI runs (`AI: Generate message…`): same flow with an explicit mode.
    pub(crate) fn run_ai_mode(&mut self, cx: &mut Context<Self>, mode: &str) {
        self.generate_with_mode(cx, mode.to_string());
    }

    fn generate_with_mode(&mut self, cx: &mut Context<Self>, mode: String) {
        if self.generating {
            self.cancel_generate(cx);
            return;
        }
        if self.pending {
            return;
        }
        let Some(dir) = self.active_dir(cx) else { return };
        let scope = if mode == "off" { "staged" } else { "all" };
        self.generating = true;
        self.generating_for = Some(dir.clone());
        cx.notify();
        let core = self.core.clone();
        let data_dir = self.data_dir.clone();
        let task_dir = dir.clone();
        let rx = runtime::core_task(async move {
            cano_core::ai::generate_commit_message(
                &data_dir,
                env!("CARGO_PKG_VERSION"),
                &core.ai_calls,
                scope,
                &task_dir,
                task_dir.clone(),
            )
            .await
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                let pinned = view.generating_for.take();
                view.generating = false;
                match &result {
                    Ok(Ok(generated)) => {
                        let generated = generated.clone();
                        if view.repos.read(cx).active_path() != pinned {
                            view.feedback.update(cx, |feedback, _| {
                                feedback.notify(
                                    "Repository changed during generation — message discarded",
                                    Some(ToastKind::Warning),
                                );
                            });
                        } else if mode == "off" {
                            let pinned_dir = pinned.unwrap_or_default();
                            let message = view.message.clone();
                            message.update(cx, |input, cx| input.set_value_programmatic(generated, cx));
                            let _ = pinned_dir;
                        } else if let Some(pinned_dir) = pinned {
                            view.ai_finish(cx, pinned_dir, generated, mode.clone());
                        }
                    }
                    Ok(Err(e)) => {
                        if e.to_lowercase().contains("cancel") {
                            view.feedback.update(cx, |feedback, _| {
                                feedback.notify("Generation cancelled", Some(ToastKind::Warning));
                            });
                        } else {
                            view.feedback.update(cx, |feedback, _| feedback.notify_error(e.clone()));
                        }
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn ai_finish(&mut self, cx: &mut Context<Self>, dir: String, text: String, mode: String) {
        let message = self.message.clone();
        message.update(cx, |input, cx| input.set_value_programmatic(text.clone(), cx));
        self.set_busy(cx, true);
        let core = self.core.clone();
        let data_dir = self.data_dir.clone();
        let push = mode == "commit-push";
        let task_dir = dir.clone();
        let rx = runtime::core_task(async move {
            stage_all(&task_dir).await?;
            let hash = commit_message(&task_dir, &text, false, &core.undo).await?;
            let mut push_err: Option<String> = None;
            if push {
                let auth = cano_core::auth::auth_git_env(&data_dir);
                if let Err(e) = cano_core::git::remotes::push(&task_dir, false, &auth).await {
                    push_err = Some(e);
                }
            }
            Ok::<(String, Option<String>), String>((hash, push_err))
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                view.set_busy(cx, false);
                match &result {
                    Ok(Ok((_, push_err))) => {
                        let message = view.message.clone();
                        message.update(cx, |input, cx| input.set_value_programmatic(String::new(), cx));
                        view.refresh_status(cx, dir.clone());
                        view.refresh_graph(cx);
                        if let Some(e) = push_err {
                            view.feedback.update(cx, |feedback, _| {
                                feedback.notify_error(format!("Committed, but push failed: {e}"));
                            });
                        } else if push {
                            view.feedback.update(cx, |feedback, _| {
                                feedback.notify("Committed successfully", Some(ToastKind::Success));
                            });
                        } else if let Some(preview) = view.core.undo.peek(&dir) {
                            let journal_id = preview.id;
                            view.feedback.update(cx, |feedback, _| {
                                let toast_id = feedback.notify_undoable("Committed successfully", ToastKind::Success);
                                feedback.register_undo(toast_id, dir.clone(), journal_id);
                            });
                        } else {
                            view.feedback.update(cx, |feedback, _| {
                                feedback.notify("Committed successfully", Some(ToastKind::Success));
                            });
                        }
                    }
                    Ok(Err(e)) => {
                        view.feedback.update(cx, |feedback, _| feedback.notify_error(e.clone()));
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    // -- tree toggles ------------------------------------------------------------------------------

    fn collapsed_set(&self, group: &str) -> &HashSet<String> {
        if group == "all" {
            &self.collapsed_all
        } else {
            &self.collapsed
        }
    }

    fn toggle_dir(&mut self, group: &str, path: &str) {
        let key = format!("{group}:{path}");
        let set = if group == "all" {
            &mut self.collapsed_all
        } else {
            &mut self.collapsed
        };
        if !set.remove(&key) {
            set.insert(key);
        }
    }

    fn toggle_all_dirs(&mut self, group: &str, dirs: &[String]) {
        if dirs.is_empty() {
            return;
        }
        let all_collapsed = dirs.iter().all(|p| self.collapsed_set(group).contains(&format!("{group}:{p}")));
        let set = if group == "all" {
            &mut self.collapsed_all
        } else {
            &mut self.collapsed
        };
        for p in dirs {
            let key = format!("{group}:{p}");
            if all_collapsed {
                set.remove(&key);
            } else {
                set.insert(key);
            }
        }
    }

    fn toggle_ignored_folder(&mut self, cx: &mut Context<Self>, folder: String) {
        if self.ignored_children.remove(&folder).is_some() {
            cx.notify();
            return;
        }
        let Some(dir) = self.active_dir(cx) else { return };
        let task_dir = dir.clone();
        let task_folder = folder.clone();
        let rx = runtime::core_task(async move { list_ignored_folder(&task_dir, &task_folder).map_err(|e| e) });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(list)) = rx.await {
                let _ = this.update(cx, |view, cx| {
                    view.ignored_children.insert(folder, Arc::from(list));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn refresh_panel(&mut self, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        let Some(dir) = self.active_dir(cx) else { return };
        self.refresh_status(cx, dir.clone());
        if self.show_ignored {
            self.ignored_for = None;
            self.ignored_children.clear();
            self.load_ignored(cx, Some(dir.clone()));
        }
        if self.ui.read(cx).file_filter_mode == "all" {
            self.load_all_files(cx, Some(dir));
        }
        cx.notify();
    }

    /// Opens the file context menu (FileContextMenu.vue) at window coords (x, y).
    fn open_file_menu(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        info: FileMenuInfo,
        x: f32,
        y: f32,
    ) {
        let Some(repo) = self.active_dir(cx) else { return };
        let abs_path = std::path::Path::new(&repo).join(&info.path);
        let exists = abs_path.exists();
        let is_file = abs_path.is_file();
        let missing = !exists;
        let can_editor = !info.directory && is_file;
        let can_browser = can_editor && is_browser_path(&info.path);
        let rev = info.rev.clone();
        let repo_for_menu = repo.clone();
        let path_for_menu = info.path.clone();
        let entity = cx.entity();

        let file_name = info.path.rsplit('/').next().unwrap_or(&info.path).to_string();
        let parent = match info.path.rsplit_once('/') {
            Some((dir, _)) if !dir.is_empty() => dir.to_string(),
            _ => "Repository root".to_string(),
        };
        let mut entries: Vec<MenuEntry> = Vec::new();
        if !info.deleted && !missing {
            let label = if info.directory {
                "Open folder".to_string()
            } else if cfg!(target_os = "macos") {
                "Reveal in Finder".to_string()
            } else {
                "Show in Explorer".to_string()
            };
            let e = entity.clone();
            let repo_c = repo.clone();
            let path_c = info.path.clone();
            let directory = info.directory;
            entries.push(MenuEntry::Item(MenuItem::new(
                label,
                if info.directory { "lucide/folder" } else { "lucide/folder-open" },
                MenuTone::Blue,
                Rc::new(move |_w, cx| {
                    let _ = e.update(cx, |v, cx| {
                        let target = std::path::Path::new(&repo_c).join(&path_c);
                        let result = if directory {
                            open_folder_path(&target)
                        } else {
                            reveal_path(&target)
                        };
                        if let Err(e) = result {
                            v.feedback.update(cx, |fb, _| fb.notify_error(e));
                            cx.notify();
                        }
                    });
                }),
            )));
        }
        entries.push(MenuEntry::Label("Inspect".into()));
        {
            let e = entity.clone();
            let repo_c = repo.clone();
            let path_c = info.path.clone();
            let disabled = info.directory || info.untracked;
            entries.push(MenuEntry::Item(
                MenuItem::new("View history", "lucide/history", MenuTone::Blue, Rc::new(move |_w, cx| {
                    let _ = e.update(cx, |v, cx| {
                        v.history.update(cx, |h, cx| {
                            h.open(
                                cx,
                                HistoryRequest {
                                    repo: repo_c.clone(),
                                    file: path_c.clone(),
                                },
                            )
                        });
                    });
                }))
                .disabled(disabled),
            ));
        }
        {
            let e = entity.clone();
            let repo_c = repo.clone();
            let path_c = info.path.clone();
            let rev_c = rev.clone();
            let disabled = info.directory || info.untracked || info.deleted;
            entries.push(MenuEntry::Item(
                MenuItem::new("Blame", "lucide/scan-search", MenuTone::Blue, Rc::new(move |_w, cx| {
                    let _ = e.update(cx, |v, cx| {
                        v.blame.update(cx, |b, cx| {
                            b.open(
                                cx,
                                BlameRequest {
                                    repo: repo_c.clone(),
                                    file: path_c.clone(),
                                    rev: rev_c.clone(),
                                },
                            )
                        });
                    });
                }))
                .disabled(disabled),
            ));
        }
        if is_previewable_path(&info.path) && !info.directory && !info.deleted {
            let e = entity.clone();
            let repo_c = repo.clone();
            let path_c = info.path.clone();
            let source = match &info.click {
                RowClick::Workdir { staged } => DiffSource::Workdir { staged: *staged },
                RowClick::Commit { hash } => DiffSource::Commit { hash: hash.clone() },
                RowClick::Stash { hash } => DiffSource::Stash { hash: hash.clone() },
                RowClick::Conflict => DiffSource::Workdir { staged: false },
            };
            entries.push(MenuEntry::Item(MenuItem::new(
                "Preview",
                "lucide/eye",
                MenuTone::Blue,
                Rc::new(move |_w, cx| {
                    let _ = e.update(cx, |v, cx| {
                        v.preview.update(cx, |p, cx| {
                            p.open(
                                cx,
                                PreviewRequest {
                                    repo: repo_c.clone(),
                                    file: path_c.clone(),
                                    source: source.clone(),
                                },
                            )
                        });
                    });
                }),
            )));
        }
        if can_browser {
            let e = entity.clone();
            let repo_c = repo.clone();
            let path_c = info.path.clone();
            entries.push(MenuEntry::Item(MenuItem::new(
                "Open in browser",
                "lucide/globe",
                MenuTone::Blue,
                Rc::new(move |_w, cx| {
                    let _ = e.update(cx, |v, cx| {
                        match cano_core::open_in::file_for_browser(&repo_c, &path_c)
                            .and_then(|p| crate::views::diff::os_open(&p))
                        {
                            Ok(()) => {}
                            Err(err) => {
                                v.feedback.update(cx, |fb, _| fb.notify_error(err));
                                cx.notify();
                            }
                        }
                    });
                }),
            )));
        }
        if can_editor {
            entries.push(MenuEntry::Sep);
            entries.push(MenuEntry::Label("Open in".into()));
            let targets = cano_core::open_in::open_in_targets(&repo);
            let mut opts: Vec<(&'static str, &'static str, &'static str)> = vec![
                ("default", "Default editor", "lucide/file-text"),
                ("vscode", "VS Code", "devicon/vscode"),
            ];
            if targets.rider.is_some() {
                opts.push(("rider", "Rider", "devicon/rider"));
            }
            if targets.kiro.is_some() {
                opts.push(("kiro", "Kiro", "thesvg-color/kiro"));
            }
            if targets.notepadpp.is_some() {
                opts.push(("notepadpp", "Notepad++", "selfhst/notepad-plus-plus"));
            }
            for (target, label, icon_name) in opts {
                let e = entity.clone();
                let repo_c = repo.clone();
                let path_c = info.path.clone();
                entries.push(MenuEntry::Item(MenuItem::new(
                    label,
                    icon_name,
                    MenuTone::Neutral,
                    Rc::new(move |_w, cx| {
                        let _ = e.update(cx, |v, cx| {
                            if let Err(err) = cano_core::open_in::open_file_in_editor(
                                target,
                                &repo_c,
                                &path_c,
                                crate::views::diff::os_open,
                            ) {
                                v.feedback.update(cx, |fb, _| fb.notify_error(err));
                                cx.notify();
                            }
                        });
                    }),
                )));
            }
        }
        if info.ignored {
            entries.push(MenuEntry::Sep);
            entries.push(MenuEntry::Label("Ignored by".into()));
            let note = info
                .ignore_note
                .clone()
                .unwrap_or_else(|| "Looking up the rule…".to_string());
            entries.push(MenuEntry::Item(
                MenuItem::new(note, "lucide/file-text", MenuTone::Neutral, Rc::new(|_w, _cx| {}))
                    .disabled(true),
            ));
            if let Some(source_file) = &info.ignore_source_file {
                let e = entity.clone();
                let repo_c = repo.clone();
                let source_c = source_file.clone();
                entries.push(MenuEntry::Item(MenuItem::new(
                    "Open rule file",
                    "lucide/file-text",
                    MenuTone::Neutral,
                    Rc::new(move |_w, cx| {
                        let _ = e.update(cx, |v, cx| {
                            if let Err(err) = cano_core::open_in::open_file_in_editor(
                                "default",
                                &repo_c,
                                &source_c,
                                crate::views::diff::os_open,
                            ) {
                                v.feedback.update(cx, |fb, _| fb.notify_error(err));
                                cx.notify();
                            }
                        });
                    }),
                )));
            }
        }
        if info.workdir && !info.deleted && !info.ignored {
            entries.push(MenuEntry::Sep);
            let mut sub: Vec<MenuEntry> = Vec::new();
            let make_ignore = |entity: &Entity<ChangesPanel>, repo: &str, rule: String, label: String, desc: &str| {
                let e = entity.clone();
                let repo_c = repo.to_string();
                MenuItem::new(
                    label,
                    "lucide/file",
                    MenuTone::Neutral,
                    Rc::new(move |_w, cx| {
                        let _ = e.update(cx, |v, cx| v.add_ignore_rule(cx, repo_c.clone(), rule.clone()));
                    }),
                )
                .desc(desc.to_string())
            };
            if !info.directory {
                sub.push(MenuEntry::Item(make_ignore(&entity, &repo, info.path.clone(), file_name.clone(), "This file only")));
                if let Some(ext) = file_extension(&info.path) {
                    sub.push(MenuEntry::Item(make_ignore(
                        &entity,
                        &repo,
                        format!("*{ext}"),
                        format!("*{ext}"),
                        &format!("Every {ext} file in the repo"),
                    )));
                }
            }
            if info.directory {
                sub.push(MenuEntry::Item(make_ignore(
                    &entity,
                    &repo,
                    format!("{}/", info.path),
                    format!("{}/", info.path),
                    "Everything in this folder",
                )));
            }
            sub.push(MenuEntry::Item(
                MenuItem::new(
                    "Tracked files are not untracked automatically.",
                    "lucide/info",
                    MenuTone::Neutral,
                    Rc::new(|_w, _cx| {}),
                )
                .disabled(true),
            ));
            entries.push(MenuEntry::Item(
                MenuItem::new(
                    "Add to .gitignore",
                    "lucide/eye-off",
                    MenuTone::Neutral,
                    Rc::new(|_w, _cx| {}),
                )
                .submenu(sub),
            ));
        }
        entries.push(MenuEntry::Sep);
        {
            let e = entity.clone();
            let name = file_name.clone();
            let directory = info.directory;
            entries.push(MenuEntry::Item(MenuItem::new(
                if directory { "Copy folder name" } else { "Copy file name" },
                "lucide/copy",
                MenuTone::Neutral,
                Rc::new(move |_w, cx| {
                    let _ = e.update(cx, |v, cx| {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(name.clone()));
                        v.feedback.update(cx, |fb, cx| {
                            fb.notify(
                                if directory { "Folder name copied" } else { "File name copied" },
                                Some(ToastKind::Success),
                            );
                            cx.notify();
                        });
                    });
                }),
            )));
        }

        // Ignored-by lookup is async in Vue; load it now and reopen the menu with the rule
        // filled in (only while a menu is still open, so a closed menu never pops back).
        if info.ignored && info.ignore_note.is_none() {
            let task_repo = repo_for_menu.clone();
            let task_path = path_for_menu.clone();
            let info = info.clone();
            let rx = runtime::core_task(async move {
                cano_core::git::files::ignore_source(&task_repo, &task_path).await
            });
            cx.spawn(async move |this, cx| {
                if let Ok(Ok(source)) = rx.await {
                    let _ = this.update(cx, |panel, cx| {
                        if !panel.menu.read(cx).is_open() {
                            return;
                        }
                        let mut refreshed = info.clone();
                        match &source {
                            Some(rule) => {
                                refreshed.ignore_note = Some(format!(
                                    "{} ({}, line {})",
                                    rule.pattern, rule.source, rule.line
                                ));
                                refreshed.ignore_source_file = Some(rule.source.clone());
                            }
                            None => {
                                refreshed.ignore_note = Some(
                                    "No rule matches this folder itself, only the files inside it.".into(),
                                );
                            }
                        }
                        // Reopen on the next frame (render has the Window menu.open needs).
                        panel.pending_menu = Some((refreshed, x, y));
                        cx.notify();
                    });
                }
            })
            .detach();
        }

        self.menu.update(cx, |menu, cx| {
            menu.open(
                window,
                cx,
                MenuState::new(
                    x,
                    y,
                    Some(MenuHeader {
                        title: file_name,
                        subtitle: parent,
                        icon: if info.directory { "lucide/folder" } else { "lucide/file" },
                        tone: if info.directory { MenuTone::Blue } else { MenuTone::Neutral },
                        mono: false,
                    }),
                    entries,
                ),
            )
        });
    }

    /// Adds a .gitignore rule from the file menu, then reloads status + lists.
    fn add_ignore_rule(&mut self, cx: &mut Context<Self>, repo: String, rule: String) {
        let task_repo = repo.clone();
        let task_rule = rule.clone();
        let feedback = self.feedback.clone();
        let rx = runtime::core_task(async move {
            let result = cano_core::git::files::add_ignore_rule(&task_repo, &task_rule).await?;
            let status = cano_core::git::status::status_for(&task_repo).await.ok();
            Ok::<_, String>((result, status))
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                match &result {
                    Ok(Ok((res, status))) => {
                        if let Some(status) = status {
                            view.repos.update(cx, |repos, _| repos.apply_status(status.clone()));
                        }
                        if res.added {
                            view.ignored_for = None;
                            view.ignored_children.clear();
                            if view.show_ignored {
                                view.load_ignored(cx, Some(repo.clone()));
                            }
                            feedback.update(cx, |fb, cx| {
                                fb.notify(
                                    format!("Added {} to .gitignore", res.rule),
                                    Some(ToastKind::Success),
                                );
                                cx.notify();
                            });
                        }
                        if view.ui.read(cx).file_filter_mode == "all" {
                            view.load_all_files(cx, Some(repo.clone()));
                        }
                    }
                    Ok(Err(e)) => {
                        feedback.update(cx, |fb, _| fb.notify_error(e.clone()));
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn continue_flow(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.active_dir(cx) else { return };
        let state = repo_state(&dir);
        if state.rebasing {
            let core = self.core.clone();
            let task_dir = dir.clone();
            let feedback = self.feedback.clone();
            let repos = self.repos.clone();
            self.set_busy(cx, true);
            let rx = runtime::core_task(async move {
                let result = cano_core::git::merge::rebase_continue(&task_dir, &core.rebases, &core.undo).await?;
                let status = cano_core::git::status::status_for(&task_dir).await.ok();
                Ok::<_, String>((result, status))
            });
            cx.spawn(async move |this, cx| {
                let result = rx.await;
                let _ = this.update(cx, |view, cx| {
                    view.set_busy(cx, false);
                    match &result {
                        Ok(Ok((rebase, status))) => {
                            if let Some(status) = status {
                                repos.update(cx, |r, _| r.apply_status(status.clone()));
                            }
                            feedback.update(cx, |fb, cx| {
                                if rebase.completed && rebase.undoable {
                                    let id = fb.notify_undoable("Rebase complete", ToastKind::Success);
                                    if let Some(preview) = view.core.undo.peek(&dir) {
                                        fb.register_undo(id, dir.clone(), preview.id);
                                    }
                                } else if rebase.completed {
                                    fb.notify("Rebase complete", Some(ToastKind::Success));
                                } else {
                                    fb.notify(
                                        "Conflicts remain - resolve them and continue",
                                        Some(ToastKind::Warning),
                                    );
                                }
                                cx.notify();
                            });
                        }
                        Ok(Err(e)) => {
                            feedback.update(cx, |fb, _| fb.notify_error(e.clone()));
                        }
                        Err(_) => {}
                    }
                    cx.notify();
                });
            })
            .detach();
        } else if state.cherry_picking {
            let task_dir = dir.clone();
            self.run_simple(
                cx,
                dir,
                async move { cano_core::git::merge::cherry_pick_continue(&task_dir).await },
                Some("Cherry-pick continued".into()),
            );
        } else {
            let task_dir = dir.clone();
            self.run_simple(
                cx,
                dir,
                async move { cano_core::git::merge::continue_merge(&task_dir).await },
                Some("Merge completed".into()),
            );
        }
    }

    fn abort_flow(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.active_dir(cx) else { return };
        let state = repo_state(&dir);
        if state.rebasing {
            let core = self.core.clone();
            let task_dir = dir.clone();
            self.run_simple(
                cx,
                dir,
                async move {
                    cano_core::git::merge::rebase_abort(&task_dir, &core.rebases)
                        .await
                        .map(|_| ())
                },
                Some("Rebase aborted".into()),
            );
        } else if state.cherry_picking {
            let task_dir = dir.clone();
            self.run_simple(
                cx,
                dir,
                async move { cano_core::git::merge::cherry_pick_abort(&task_dir).await },
                Some("Cherry-pick aborted".into()),
            );
        } else {
            let task_dir = dir.clone();
            self.run_simple(
                cx,
                dir,
                async move { cano_core::git::merge::abort_merge(&task_dir).await },
                Some("Merge aborted".into()),
            );
        }
    }

    pub fn stash_view_hash(&self) -> Option<String> {
        self.stash_view.as_ref().map(|s| s.hash.clone())
    }

    /// Shows (or clears, with None) a stash's files — the Sidebar stash-row toggle.
    pub fn set_stash_view(&mut self, cx: &mut Context<Self>, view: Option<StashView>) {
        let reload = match (&self.stash_view, &view) {
            (Some(old), Some(new)) => old.hash != new.hash || old.repo != new.repo,
            (None, Some(_)) => true,
            _ => false,
        };
        self.stash_view = view.clone();
        self.sync_summary(cx);
        if reload {
            self.stash_files = Arc::from([]);
            if let Some(stash) = view {
                self.stash_loading = true;
                let repo = stash.repo.clone();
                let hash = stash.hash.clone();
                let rx = runtime::core_task(async move {
                    cano_core::git::files::stash_files(&repo, &hash).await
                });
                cx.spawn(async move |this, cx| {
                    let result = rx.await;
                    let _ = this.update(cx, |panel, cx| {
                        panel.stash_loading = false;
                        if let Ok(Ok(files)) = result {
                            panel.stash_files = Arc::from(files);
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
        }
        cx.notify();
    }

    fn open_diff(&self, cx: &mut Context<Self>, path: &str, click: &RowClick) {
        let Some(repo) = self.active_dir(cx) else { return };
        if matches!(click, RowClick::Conflict) {
            self.conflict.update(cx, |view, cx| {
                view.open(
                    cx,
                    ConflictRequest {
                        repo: repo.clone(),
                        file: path.to_string(),
                    },
                )
            });
            return;
        }
        let source = match click {
            RowClick::Workdir { staged } => DiffSource::Workdir { staged: *staged },
            RowClick::Commit { hash } => DiffSource::Commit { hash: hash.clone() },
            RowClick::Stash { hash } => DiffSource::Stash { hash: hash.clone() },
            RowClick::Conflict => unreachable!("handled above"),
        };
        let request = crate::views::diff::DiffRequest {
            repo,
            file: path.to_string(),
            source,
        };
        self.diff.update(cx, |view, cx| view.open(cx, request));
    }
}

trait IfEmpty {
    fn if_empty(&self, fallback: &str) -> String;
}
impl IfEmpty for String {
    fn if_empty(&self, fallback: &str) -> String {
        if self.is_empty() {
            fallback.to_string()
        } else {
            self.clone()
        }
    }
}

// ---------------------------------------------------------------------------
// Small shared buttons
// ---------------------------------------------------------------------------

/// One button in the `.file-view-controls` segmented pill (29x26, pill radius, 15px glyph).
fn file_mode_button<F>(
    cx: &mut Context<ChangesPanel>,
    id: String,
    group: &'static str,
    icon_name: &'static str,
    icon_color: Hsla,
    hover_icon_color: Hsla,
    bg: Hsla,
    hover_bg: Hsla,
    on_click: F,
) -> gpui::Stateful<Div>
where
    F: Fn(&mut ChangesPanel, &ClickEvent, &mut Window, &mut Context<ChangesPanel>) + 'static,
{
    div()
        .id(SharedString::from(id))
        .group(group)
        .w(px(29.0))
        .h(px(26.0))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(bg.a > 0.001, |el| el.bg(bg))
        .hover(move |style| style.bg(hover_bg))
        .on_click(cx.listener(on_click))
        .child(
            icon(icon_name, 15.0, icon_color)
                .group_hover(group, move |style| style.text_color(hover_icon_color)),
        )
}

/// `.file-controls-divider`: 1x20 hairline between the view-control buttons.
fn file_controls_divider(theme: &Theme) -> Div {
    div()
        .flex_none()
        .w(px(1.0))
        .h(px(20.0))
        .mx(px(6.0))
        .bg(theme.line_soft)
}

/// `.file-view-controls`: surface-2 pill with 3px padding holding the header's mode buttons.
fn file_view_controls(theme: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .h(px(32.0))
        .p(px(3.0))
        .rounded_full()
        .bg(theme.surface_2)
        .border_1()
        .border_color(theme.line_soft)
}

fn row_icon_button<F>(
    cx: &mut Context<ChangesPanel>,
    id: String,
    icon_name: &'static str,
    color: Hsla,
    on_click: F,
) -> gpui::Stateful<Div>
where
    F: Fn(&mut ChangesPanel, &ClickEvent, &mut Window, &mut Context<ChangesPanel>) + 'static,
{
    div()
        .id(SharedString::from(id))
        .size(px(24.0))
        .rounded_full()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |style| style.bg(theme::tint(color, 0.15)))
        .on_click(cx.listener(on_click))
        .child(icon(icon_name, 14.0, color))
}

fn link_button<F>(
    cx: &mut Context<ChangesPanel>,
    id: String,
    label: &str,
    color: Hsla,
    scale: f32,
    on_click: F,
) -> gpui::Stateful<Div>
where
    F: Fn(&mut ChangesPanel, &ClickEvent, &mut Window, &mut Context<ChangesPanel>) + 'static,
{
    div()
        .id(SharedString::from(id))
        .px(px(6.0))
        .py(px(2.0))
        .rounded(px(4.0))
        .cursor_pointer()
        .text_size(px(11.0 * scale))
        .text_color(color)
        .on_click(cx.listener(on_click))
        .child(label.to_string())
}

/// `.group-empty`: 11px muted hint row under a group header.
fn group_empty(theme: &Theme, scale: f32, text: &str) -> AnyElement {
    div()
        .px(px(13.0))
        .pt(px(5.0))
        .pb(px(9.0))
        .text_size(px(11.0 * scale))
        .text_color(theme.text_muted)
        .child(text.to_string())
        .into_any_element()
}

/// `.commit-file-stats` in a details group header: mono 10px semibold `+N` / `-N`.
fn commit_totals(theme: &Theme, scale: f32, additions: u64, deletions: u64) -> AnyElement {
    let mut stats = div()
        .flex()
        .items_center()
        .gap(px(5.0))
        .font(theme.mono_font())
        .text_size(px(10.0 * scale))
        .font_weight(gpui::FontWeight::SEMIBOLD);
    if additions > 0 {
        stats = stats.child(
            div()
                .text_color(theme.green)
                .child(format!("+{}", group_thousands(additions))),
        );
    }
    if deletions > 0 {
        stats = stats.child(
            div()
                .text_color(theme.red)
                .child(format!("-{}", group_thousands(deletions))),
        );
    }
    stats.into_any_element()
}

/// Per-file `.commit-file-stats` tail in commit/stash details.
fn file_stats_tail(theme: &Theme, scale: f32, additions: u64, deletions: u64) -> AnyElement {
    let mut stats = div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(5.0))
        .font(theme.mono_font())
        .text_size(px(10.0 * scale))
        .font_weight(gpui::FontWeight::SEMIBOLD);
    if additions > 0 {
        stats = stats.child(
            div()
                .text_color(theme.green)
                .child(format!("+{}", group_thousands(additions))),
        );
    }
    if deletions > 0 {
        stats = stats.child(
            div()
                .text_color(theme.red)
                .child(format!("-{}", group_thousands(deletions))),
        );
    }
    stats.into_any_element()
}

impl Render for ChangesPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some((info, x, y)) = self.pending_menu.take() {
            self.open_file_menu(window, cx, info, x, y);
        }
        let theme = theme::active(cx);
        let ui = self.ui.read(cx).clone();
        let scale = (ui.font_size as f32 / 14.0) * (ui.zoom as f32 / 100.0);
        let selected_hash = self.repos.read(cx).graph.selected_hash.clone();
        if self.stash_view.is_some() {
            self.render_stash_mode(cx, &theme, &ui, scale)
        } else if selected_hash.is_some() {
            self.render_commit_mode(cx, &theme, &ui, scale)
        } else {
            self.render_workdir(cx, &theme, &ui, scale)
        }
        .into_any_element()
    }
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

impl ChangesPanel {
    fn group_header(
        &self,
        cx: &mut Context<Self>,
        theme: &Theme,
        scale: f32,
        title: &str,
        count: usize,
        group: Option<&str>,
        dirs: &[String],
        flat: bool,
        divider: bool,
        actions: Vec<AnyElement>,
    ) -> gpui::Stateful<Div> {
        let can_toggle = group.is_some() && !flat && !dirs.is_empty();
        let all_collapsed = can_toggle
            && dirs.iter().all(|p| self.collapsed_set(group.unwrap()).contains(&format!("{}:{p}", group.unwrap())));
        let mut header = div()
            .id(SharedString::from(format!("chg-group-{title}")))
            .group("chg-group-hdr")
            .h(px(30.0))
            .pl(px(15.0))
            .pr(px(8.0))
            .flex()
            .items_center()
            .flex_none()
            .when(divider, |h| {
                h.mt(px(6.0)).border_t_1().border_color(theme.line_soft)
            });
        if can_toggle {
            let group_name = group.unwrap().to_string();
            let dirs_owned = dirs.to_vec();
            header = header.cursor_pointer().on_click(cx.listener(move |view, _ev, _w, cx| {
                view.toggle_all_dirs(&group_name, &dirs_owned);
                cx.notify();
            }));
        }
        let mut left = div().flex_1().min_w_0().flex().items_center().gap(px(5.0));
        if can_toggle {
            let group_name = group.unwrap().to_string();
            let dirs_owned = dirs.to_vec();
            left = left.child(
                div()
                    .id(SharedString::from(format!("chg-collapse-all-{title}")))
                    .size(px(22.0))
                    .ml(px(-4.0))
                    .mr(px(2.0))
                    .rounded_full()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme.surface_hover))
                    .on_click(cx.listener(move |view, _ev, _w, cx| {
                        cx.stop_propagation();
                        view.toggle_all_dirs(&group_name, &dirs_owned);
                        cx.notify();
                    }))
                    .child(icon(
                        if all_collapsed {
                            "lucide/chevrons-up-down"
                        } else {
                            "lucide/chevrons-down-up"
                        },
                        13.0,
                        if all_collapsed { theme.green } else { theme.text_muted },
                    )),
            );
        }
        left = left
            .child(
                div()
                    .text_size(px(10.0 * scale))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(theme.text_muted)
                    .child(title.to_uppercase())
                    .group_hover("chg-group-hdr", move |style| style.text_color(theme.text_secondary)),
            )
            .child(div().flex_1())
            .child(
                div()
                    .pr(px(4.0))
                    .text_size(px(10.0 * scale))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.text_muted)
                    .child(count.to_string()),
            );
        header = header.child(left);
        if !actions.is_empty() {
            header = header.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .flex_none()
                    .ml(px(4.0))
                    .children(actions),
            );
        }
        header
    }

    fn dir_row(
        &self,
        cx: &mut Context<Self>,
        theme: &Theme,
        scale: f32,
        group: &str,
        row: &FlatRow,
        actions: Vec<AnyElement>,
    ) -> gpui::Stateful<Div> {
        let collapsed = self.collapsed_set(group).contains(&format!("{group}:{}", row.path));
        let toggle_path = row.path.clone();
        let toggle_group = group.to_string();
        let menu_path = row.path.clone();
        let menu_group = group.to_string();
        div()
            .id(SharedString::from(format!("chg-dir-{group}-{}", row.path)))
            .group(ROW_GROUP)
            .h(px(26.0))
            .my(px(1.0))
            .mx(px(6.0))
            .pl(px(12.0 + row.depth as f32 * 14.0))
            .pr(px(10.0))
            .rounded_full()
            .flex()
            .items_center()
            .gap(px(6.0))
            .cursor_pointer()
            .hover(move |style| style.bg(theme.surface_hover))
            .on_click(cx.listener(move |view, _ev, _w, cx| {
                view.toggle_dir(&toggle_group, &toggle_path);
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |view, ev: &gpui::MouseDownEvent, window, cx| {
                    let click = match menu_group.as_str() {
                        "commit" => RowClick::Commit {
                            hash: view.repos.read(cx).graph.selected_hash.clone().unwrap_or_default(),
                        },
                        "stash" => RowClick::Stash {
                            hash: view.stash_view.as_ref().map(|s| s.hash.clone()).unwrap_or_default(),
                        },
                        _ => RowClick::Workdir { staged: false },
                    };
                    let info = FileMenuInfo::from_row(&menu_path, click, "", false, true);
                    view.open_file_menu(window, cx, info, ev.position.x.as_f32(), ev.position.y.as_f32());
                }),
            )
            .child(icon(
                if collapsed {
                    "lucide/chevron-right"
                } else {
                    "lucide/chevron-down"
                },
                13.0,
                theme.text_muted,
            ))
            .child(icon("lucide/folder", 14.0, theme::with_alpha(theme.teal, 0.75)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(12.0 * scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_secondary)
                            .child(row.name.clone()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(10.0 * scale))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.text_muted)
                            .child(row.count.to_string()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .ml(px(2.0))
                    .children(actions)
                    .invisible()
                    .group_hover(ROW_GROUP, |style| style.visible()),
            )
    }

    fn file_row(
        &self,
        cx: &mut Context<Self>,
        theme: &Theme,
        scale: f32,
        id_prefix: &str,
        row: &FlatRow,
        badge: &str,
        deleted: bool,
        tail: Vec<AnyElement>,
        click: RowClick,
    ) -> gpui::Stateful<Div> {
        let click_path = row.path.clone();
        let menu_path = row.path.clone();
        let menu_click = click.clone();
        let menu_deleted = deleted;
        let menu_badge = badge.to_string();
        let dimmed = matches!(click, RowClick::Workdir { .. })
            && badge != "?"
            && badge != "A"
            && self
                .solo_files
                .as_ref()
                .is_some_and(|set| !set.is_empty() && !set.contains(&row.path));
        let selected = self.open_file.as_ref().is_some_and(|(file, source)| file == &row.path && click.shows(source));
        // Stage/discard buttons appear on hover or on the selected row; stats and Resolve stay visible (Vue `.file-row .icon-btn`).
        let hover_actions = matches!(click, RowClick::Workdir { .. }) && !selected;
        let tail = div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .children(tail)
            .when(hover_actions, |actions| actions.invisible().group_hover(ROW_GROUP, |style| style.visible()));
        div()
            .id(SharedString::from(format!("{id_prefix}-{}", row.path)))
            .h(px(26.0))
            .my(px(1.0))
            .mx(px(6.0))
            .pl(px(12.0 + row.depth as f32 * 14.0))
            .pr(px(10.0))
            .rounded_full()
            .group(ROW_GROUP)
            .when(selected, |row| row.bg(theme::mix(theme.surface_1, theme.teal, 0.14)))
            .flex()
            .items_center()
            .gap(px(8.0))
            .cursor_pointer()
            .when(!selected, |row| row.hover(move |style| style.bg(theme.surface_hover)))
            .on_click(cx.listener(move |view, _ev, _w, cx| {
                view.open_diff(cx, &click_path, &click);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |view, ev: &gpui::MouseDownEvent, window, cx| {
                    let info = FileMenuInfo::from_row(&menu_path, menu_click.clone(), &menu_badge, menu_deleted, false);
                    view.open_file_menu(window, cx, info, ev.position.x.as_f32(), ev.position.y.as_f32());
                }),
            )
            .child(
                div()
                    .w(px(19.0))
                    .flex_none()
                    .text_center()
                    .text_size(px(11.0 * scale))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(status_color(theme, badge))
                    // Untracked files read as added, as in the Vue panel.
                    .child(if badge == "?" { "A".to_string() } else { badge.to_string() }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(13.0 * scale))
                    .text_color(if deleted {
                        theme.red
                    } else if dimmed {
                        theme.text_muted
                    } else {
                        theme.text
                    })
                    .child(row.name.clone()),
            )
            .child(tail)
    }

    fn ignored_rows(
        &self,
        cx: &mut Context<Self>,
        theme: &Theme,
        scale: f32,
        entries: &[String],
        depth: usize,
        out: &mut Vec<AnyElement>,
    ) {
        for entry in entries {
            if let Some(name) = entry.strip_suffix('/') {
                let folder = entry.clone();
                let folder_menu = entry.clone();
                let expanded = self.ignored_children.contains_key(entry);
                let row = div()
                    .id(SharedString::from(format!("chg-ignored-dir-{entry}")))
                    .h(px(26.0))
                    .my(px(1.0))
                    .mx(px(6.0))
                    .pl(px(12.0 + depth as f32 * 14.0))
                    .pr(px(10.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme.surface_hover))
                    .on_click(cx.listener(move |view, _ev, _w, cx| {
                        view.toggle_ignored_folder(cx, folder.clone());
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |view, ev: &gpui::MouseDownEvent, window, cx| {
                            let path = folder_menu.trim_end_matches('/').to_string();
                            let info = FileMenuInfo::for_ignored(&path, true);
                            view.open_file_menu(window, cx, info, ev.position.x.as_f32(), ev.position.y.as_f32());
                        }),
                    )
                    .child(icon(
                        if expanded {
                            "lucide/chevron-down"
                        } else {
                            "lucide/chevron-right"
                        },
                        13.0,
                        theme.text_muted,
                    ))
                    .child(icon("lucide/folder", 14.0, theme::with_alpha(theme.teal, 0.75)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(12.0 * scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_secondary)
                            .child(name.rsplit('/').next().unwrap_or(name).to_string()),
                    );
                out.push(row.into_any_element());
                if let Some(children) = self.ignored_children.get(entry) {
                    let children: Vec<String> = children.to_vec();
                    self.ignored_rows(cx, theme, scale, &children, depth + 1, out);
                }
            } else {
                let name = entry.rsplit('/').next().unwrap_or(entry).to_string();
                let menu_path = entry.clone();
                out.push(
                    div()
                        .id(SharedString::from(format!("chg-ignored-file-{entry}")))
                        .h(px(26.0))
                        .my(px(1.0))
                        .mx(px(6.0))
                        .pl(px(12.0 + depth as f32 * 14.0))
                        .pr(px(10.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .hover(move |style| style.bg(theme.surface_hover))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |view, ev: &gpui::MouseDownEvent, window, cx| {
                                let info = FileMenuInfo::for_ignored(&menu_path, false);
                                view.open_file_menu(window, cx, info, ev.position.x.as_f32(), ev.position.y.as_f32());
                            }),
                        )
                        .text_size(px(13.0 * scale))
                        .text_color(theme.text_muted)
                        .opacity(0.45)
                        .child(name)
                        .into_any_element(),
                );
            }
        }
    }

    fn render_workdir(&mut self, cx: &mut Context<Self>, theme: &Theme, ui: &UiSettings, scale: f32) -> Div {
        let flat = ui.file_view_mode == "flat";
        let mode_all = ui.file_filter_mode == "all";
        let status = self.active_status(cx);
        let groups = status.as_ref().map(|s| group_files(&s.files)).unwrap_or_default();
        let merging = self
            .active_dir(cx)
            .map(|dir| repo_state(&dir).merging)
            .unwrap_or(false);

        // Header: title + view/scope/ignored/refresh controls (FilePanel .panel-heading).
        let view_icon = if ui.file_view_mode == "tree" {
            "lucide/list"
        } else {
            "lucide/folder-tree"
        };
        let active_tint = theme::tint(theme.green, 0.18);
        let controls = file_view_controls(theme)
            .child(file_mode_button(
                cx,
                "chg-toggle-view".to_string(),
                "chg-fmc-view",
                view_icon,
                theme.text_muted,
                theme.text,
                theme::with_alpha(theme.surface_2, 0.0),
                theme.surface_hover,
                |view, _ev, _w, cx| {
                    view.ui.update(cx, |ui, _| {
                        ui.file_view_mode = if ui.file_view_mode == "tree" {
                            "flat".to_string()
                        } else {
                            "tree".to_string()
                        };
                        ui.save();
                    });
                    cx.notify();
                },
            ))
            .child(file_controls_divider(theme))
            .child(file_mode_button(
                cx,
                "chg-toggle-scope".to_string(),
                "chg-fmc-scope",
                "lucide/list-tree",
                if mode_all { theme.green } else { theme.text_muted },
                if mode_all { theme.green } else { theme.text },
                if mode_all { active_tint } else { theme::with_alpha(theme.surface_2, 0.0) },
                if mode_all { active_tint } else { theme.surface_hover },
                |view, _ev, _w, cx| {
                    view.ui.update(cx, |ui, _| {
                        ui.file_filter_mode = if ui.file_filter_mode == "all" {
                            "changed".to_string()
                        } else {
                            "all".to_string()
                        };
                        ui.save();
                    });
                    if view.ui.read(cx).file_filter_mode == "all" {
                        view.collapse_all_pending = true;
                        view.collapsed_all.clear();
                    }
                    view.sync_workdir(cx);
                    cx.notify();
                },
            ))
            .child(file_controls_divider(theme))
            .child(file_mode_button(
                cx,
                if self.show_ignored {
                    "chg-hide-ignored"
                } else {
                    "chg-show-ignored"
                }
                .to_string(),
                "chg-fmc-ignore",
                if self.show_ignored {
                    "lucide/eye"
                } else {
                    "lucide/eye-off"
                },
                if self.show_ignored { theme.green } else { theme.text_muted },
                if self.show_ignored { theme.green } else { theme.text },
                if self.show_ignored { active_tint } else { theme::with_alpha(theme.surface_2, 0.0) },
                if self.show_ignored { active_tint } else { theme.surface_hover },
                |view, _ev, _w, cx| {
                    view.show_ignored = !view.show_ignored;
                    if view.show_ignored {
                        view.ignored_for = None;
                        view.ignored_children.clear();
                        view.sync_workdir(cx);
                    }
                    cx.notify();
                },
            ))
            .child(file_controls_divider(theme))
            .child(file_mode_button(
                cx,
                "chg-refresh".to_string(),
                "chg-fmc-refresh",
                "lucide/refresh-cw",
                theme.orange,
                theme.orange,
                theme::with_alpha(theme.surface_2, 0.0),
                theme::tint(theme.orange, 0.15),
                |view, _ev, _w, cx| view.refresh_panel(cx),
            ));
        let header = div()
            .h(px(38.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .flex_none()
            .bg(theme::mix(theme.surface_1, theme.surface_0, 0.72))
            .border_b_1()
            .border_color(theme.line_soft)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(icon("lucide/file-diff", 16.0, theme.teal))
                    .child(
                        div()
                            .text_size(px(12.0 * scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child("Changes".to_string()),
                    ),
            )
            .child(div().flex_1())
            .child(controls);

        let mut body: Vec<AnyElement> = Vec::new();
        let mut any_group = false;
        if mode_all {
            let files: Vec<String> = self
                .all_files_for
                .as_ref()
                .zip(self.all_files.as_ref())
                .filter(|(for_path, _)| Some(for_path.as_str()) == self.active_dir(cx).as_deref())
                .map(|(_, list)| list.to_vec())
                .unwrap_or_default();
            let mut dirs = Vec::new();
            if !flat {
                dir_paths(&build_tree(&files), &mut dirs);
            }
            body.push(
                self.group_header(cx, theme, scale, "All files", files.len(), Some("all"), &dirs, flat, false, Vec::new())
                    .into_any_element(),
            );
            if files.is_empty() {
                body.push(group_empty(theme, scale, "No files"));
            }
            let entry_map: HashMap<String, FileEntry> = status
                .as_ref()
                .map(|s| s.files.iter().map(|f| (f.path.clone(), f.clone())).collect())
                .unwrap_or_default();
            for row in make_rows(&files, "all", &self.collapsed_all, flat) {
                if row.is_dir {
                    body.push(self.dir_row(cx, theme, scale, "all", &row, Vec::new()).into_any_element());
                } else {
                    let badge = entry_map
                        .get(&row.path)
                        .map(|e| {
                            if e.unstaged == "?" {
                                "?".to_string()
                            } else if e.staged != " " && !e.staged.is_empty() {
                                e.staged.clone()
                            } else {
                                e.unstaged.clone()
                            }
                        })
                        .unwrap_or_else(|| " ".to_string());
                    body.push(
                        self.file_row(cx, theme, scale, "chg-all", &row, &badge, badge == "D", Vec::new(), RowClick::Workdir { staged: false })
                            .into_any_element(),
                    );
                }
            }
        } else {
            // Conflicted (always flat in Vue).
            if !groups.conflicted.is_empty() {
                let count = groups.conflicted.len();
                let mark_all_path = groups.conflicted.iter().map(|f| f.path.clone()).collect::<Vec<_>>();
                let mark_all_btn = link_button(cx, "chg-mark-all-resolved".to_string(), "Mark all resolved", theme.orange, scale, {
                    let paths = mark_all_path.clone();
                    move |view, _ev, _w, cx| {
                        let n = paths.len();
                        view.mark_resolved(cx, paths.clone(), format!("Marked {n} files resolved"));
                    }
                });
                body.push(
                    self.group_header(
                        cx,
                        theme,
                        scale,
                        "Conflicted files",
                        count,
                        None,
                        &[],
                        true,
                        any_group,
                        vec![mark_all_btn.into_any_element()],
                    )
                    .into_any_element(),
                );
                any_group = true;
                for file in &groups.conflicted {
                    let row = FlatRow {
                        is_dir: false,
                        name: file.path.clone(),
                        path: file.path.clone(),
                        depth: 0,
                        count: 0,
                    };
                    let resolve_path = file.path.clone();
                    let resolve_btn = div()
                        .id(SharedString::from(format!("chg-resolve-{}", file.path)))
                        .px(px(9.0))
                        .py(px(3.0))
                        .rounded_full()
                        .border_1()
                        .border_color(theme::tint(theme.orange, 0.45))
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .cursor_pointer()
                        .text_size(px(10.0 * scale))
                        .text_color(theme.orange)
                        .hover(move |style| style.bg(theme::tint(theme.orange, 0.14)).border_color(theme.orange))
                        .on_click(cx.listener(move |view, _ev, _w, cx| {
                            cx.stop_propagation();
                            let p = resolve_path.clone();
                            view.mark_resolved(cx, vec![p.clone()], format!("{p}: resolved"));
                        }))
                        .child(icon("lucide/check", 12.0, theme.orange))
                        .child("Resolve".to_string());
                    body.push(
                        self.file_row(cx, theme, scale, "chg-conflict", &row, "U", false, vec![resolve_btn.into_any_element()], RowClick::Conflict)
                            .into_any_element(),
                    );
                }
            }

            // Staged.
            if !groups.staged.is_empty() {
                let staged_map: HashMap<String, FileEntry> =
                    groups.staged.iter().map(|f| (f.path.clone(), f.clone())).collect();
                let staged_paths: Vec<String> = groups.staged.iter().map(|f| f.path.clone()).collect();
                let mut dirs = Vec::new();
                if !flat {
                    dir_paths(&build_tree(&staged_paths), &mut dirs);
                }
                let unstage_all_btn = link_button(cx, "chg-unstage-all".to_string(), "Unstage all", theme.orange, scale, |view, _ev, _w, cx| {
                    view.unstage_all(cx);
                });
                body.push(
                    self.group_header(
                        cx,
                        theme,
                        scale,
                        if merging { "Resolved files" } else { "Staged files" },
                        groups.staged.len(),
                        Some("staged"),
                        &dirs,
                        flat,
                        any_group,
                        vec![unstage_all_btn.into_any_element()],
                    )
                    .into_any_element(),
                );
                any_group = true;
                let staged_entries = groups.staged.clone();
                for row in make_rows(&staged_paths, "staged", &self.collapsed, flat) {
                    if row.is_dir {
                        let prefix = format!("{}/", row.path);
                        let under: Vec<String> = staged_entries
                            .iter()
                            .filter(|f| f.path.starts_with(&prefix))
                            .map(|f| f.path.clone())
                            .collect();
                        let unstage_btn = row_icon_button(cx, format!("chg-unstage-dir-{}", row.path), "lucide/minus", theme.text_secondary, {
                            let paths = under.clone();
                            move |view, _ev, _w, cx| {
                                cx.stop_propagation();
                                view.unstage_paths(cx, paths.clone());
                            }
                        });
                        body.push(self.dir_row(cx, theme, scale, "staged", &row, vec![unstage_btn.into_any_element()]).into_any_element());
                    } else if let Some(entry) = staged_map.get(&row.path) {
                        let unstage_path = entry.path.clone();
                        let unstage_btn = row_icon_button(cx, format!("chg-unstage-{}", entry.path), "lucide/minus", theme.text_secondary, {
                            move |view, _ev, _w, cx| {
                                cx.stop_propagation();
                                view.unstage_paths(cx, vec![unstage_path.clone()]);
                            }
                        });
                        body.push(
                            self.file_row(
                                cx,
                                theme,
                                scale,
                                "chg-staged",
                                &row,
                                &entry.staged,
                                entry.staged == "D",
                                vec![unstage_btn.into_any_element()],
                                RowClick::Workdir { staged: true },
                            )
                            .into_any_element(),
                        );
                    }
                }
            }

            // Unstaged (tracked + untracked merged, as in Vue).
            let mut unstaged_all_entries = groups.unstaged.clone();
            unstaged_all_entries.extend(groups.untracked.iter().cloned());
            let unstaged_map: HashMap<String, FileEntry> =
                unstaged_all_entries.iter().map(|f| (f.path.clone(), f.clone())).collect();
            let unstaged_paths: Vec<String> = unstaged_all_entries.iter().map(|f| f.path.clone()).collect();
            let mut dirs = Vec::new();
            if !flat {
                dir_paths(&build_tree(&unstaged_paths), &mut dirs);
            }
            let mut unstaged_actions: Vec<AnyElement> = Vec::new();
            if !groups.unstaged.is_empty() {
                unstaged_actions.push(
                    link_button(cx, "chg-discard-all".to_string(), "Discard all", theme.red, scale, |view, _ev, _w, cx| {
                        view.discard_all_unstaged(cx);
                    })
                    .into_any_element(),
                );
            }
            if !groups.unstaged.is_empty() || !groups.untracked.is_empty() {
                unstaged_actions.push(
                    link_button(cx, "chg-stage-all".to_string(), "Stage all", theme.green, scale, |view, _ev, _w, cx| {
                        view.stage_all(cx);
                    })
                    .into_any_element(),
                );
            }
            body.push(
                self.group_header(
                    cx,
                    theme,
                    scale,
                    "Unstaged",
                    unstaged_all_entries.len(),
                    Some("unstaged"),
                    &dirs,
                    flat,
                    any_group,
                    unstaged_actions,
                )
                .into_any_element(),
            );
            if unstaged_all_entries.is_empty() {
                let text = if status.as_ref().map(|s| s.files.is_empty()).unwrap_or(true) {
                    "Working tree clean"
                } else {
                    "No unstaged changes"
                };
                body.push(group_empty(theme, scale, text));
            }
            for row in make_rows(&unstaged_paths, "unstaged", &self.collapsed, flat) {
                if row.is_dir {
                    let prefix = format!("{}/", row.path);
                    let under: Vec<String> = unstaged_all_entries
                        .iter()
                        .filter(|f| f.path.starts_with(&prefix))
                        .map(|f| f.path.clone())
                        .collect();
                    let dir_path_for_discard = row.path.clone();
                    let entries_for_discard = unstaged_all_entries.clone();
                    let stage_btn = row_icon_button(cx, format!("chg-stage-dir-{}", row.path), "lucide/plus", theme.green, {
                        let paths = under.clone();
                        move |view, _ev, _w, cx| {
                            cx.stop_propagation();
                            view.stage_paths(cx, paths.clone());
                        }
                    });
                    let discard_btn = row_icon_button(cx, format!("chg-discard-dir-{}", row.path), "lucide/rotate-ccw", theme.red, {
                        move |view, _ev, _w, cx| {
                            cx.stop_propagation();
                            view.discard_dir(cx, &dir_path_for_discard, &entries_for_discard);
                        }
                    });
                    body.push(
                        self.dir_row(
                            cx,
                            theme,
                            scale,
                            "unstaged",
                            &row,
                            vec![stage_btn.into_any_element(), discard_btn.into_any_element()],
                        )
                        .into_any_element(),
                    );
                } else if let Some(entry) = unstaged_map.get(&row.path) {
                    let stage_path = entry.path.clone();
                    let discard_entry = entry.clone();
                    let stage_btn = row_icon_button(cx, format!("chg-stage-{}", entry.path), "lucide/plus", theme.green, {
                        move |view, _ev, _w, cx| {
                            cx.stop_propagation();
                            view.stage_paths(cx, vec![stage_path.clone()]);
                        }
                    });
                    let discard_btn = row_icon_button(cx, format!("chg-discard-{}", entry.path), "lucide/rotate-ccw", theme.red, {
                        move |view, _ev, _w, cx| {
                            cx.stop_propagation();
                            view.discard_file(cx, &discard_entry);
                        }
                    });
                    body.push(
                        self.file_row(
                            cx,
                            theme,
                            scale,
                            "chg-unstaged",
                            &row,
                            &entry.unstaged,
                            entry.unstaged == "D",
                            vec![stage_btn.into_any_element(), discard_btn.into_any_element()],
                            RowClick::Workdir { staged: false },
                        )
                        .into_any_element(),
                    );
                }
            }
        }

        let files_scroll = div()
            .id("workdir-files")
            .flex_1()
            .min_h_0()
            .pt(px(6.0))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .children(body);

        let mut root = div()
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(theme.surface_1)
            .font(theme.ui_font())
            .text_size(px(13.0 * scale))
            .text_color(theme.text)
            .child(header)
            .child(files_scroll);

        if self.show_ignored && !mode_all {
            let ignored_height = ui.ignored_height;
            let mut ignored_rows: Vec<AnyElement> = Vec::new();
            if self.ignored_loading {
                ignored_rows.push(group_empty(theme, scale, "Loading…"));
            } else {
                let top: Vec<String> = self.ignored.to_vec();
                self.ignored_rows(cx, theme, scale, &top, 0, &mut ignored_rows);
            }
            root = root.child(
                div()
                    .flex_none()
                    .border_t_1()
                    .border_color(theme.line_soft)
                    .child(
                        div()
                            .h(px(30.0))
                            .pl(px(15.0))
                            .pr(px(8.0))
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .border_b_1()
                            .border_color(theme.line_soft)
                            .child(
                                div()
                                    .text_size(px(10.0 * scale))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(theme.text_muted)
                                    .child("Ignored".to_string()),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0 * scale))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.text_muted)
                                    .child(
                                        if self.ignored_loading {
                                            String::new()
                                        } else {
                                            self.ignored.len().to_string()
                                        },
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .id("ignored-files")
                            .h(px(ignored_height))
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .children(ignored_rows),
                    ),
            );
        }

        root.child(self.commit_box(cx, theme, ui, scale, &groups, merging))
    }

    fn commit_box(
        &self,
        cx: &mut Context<Self>,
        theme: &Theme,
        ui: &UiSettings,
        scale: f32,
        groups: &WorkdirGroups,
        merging: bool,
    ) -> Div {
        let message_text = self.message.read(cx).value().to_string();
        let first_line_len = message_text.lines().next().unwrap_or("").chars().count();
        let counter_color = if first_line_len > 72 {
            theme.red
        } else if first_line_len > 50 {
            theme.orange
        } else {
            theme.text_muted
        };
        let staged_empty = groups.staged.is_empty();
        let commit_disabled = self.pending || message_text.trim().is_empty() || staged_empty;
        let flow = self.active_dir(cx).map(|dir| repo_state(&dir));
        let is_merging = merging || flow.as_ref().map(|s| s.merging).unwrap_or(false);
        let is_rebasing = flow.as_ref().map(|s| s.rebasing).unwrap_or(false);
        let is_cherry = flow.as_ref().map(|s| s.cherry_picking).unwrap_or(false);
        let in_conflict_flow = is_merging || is_rebasing || is_cherry;
        let rebasing_no_conflicts = is_rebasing && groups.conflicted.is_empty();
        let can_generate = self.can_generate(cx, in_conflict_flow);
        let summary_height = ui.summary_height;

        // `.commit-box`: 12px padding, 8px gap, surface-0 at 62% over the panel, hairline top.
        let mut box_el = div()
            .relative()
            .flex_none()
            .border_t_1()
            .border_color(theme.line_soft)
            .bg(theme::tint(theme.surface_0, 0.62))
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(8.0));

        if in_conflict_flow {
            let can_continue = groups.conflicted.is_empty() && !self.pending;
            let continue_label = if self.pending {
                if is_merging && !is_cherry {
                    "Merging."
                } else {
                    "Continuing."
                }
            } else if is_rebasing {
                "Continue rebase"
            } else if is_cherry {
                "Continue cherry-pick"
            } else {
                "Continue merge"
            };
            let abort_label = if is_rebasing {
                "Abort rebase"
            } else if is_cherry {
                "Abort cherry-pick"
            } else {
                "Abort merge"
            };
            let continue_bg = if can_continue {
                theme::mix(theme::hsla(0x000000ff), theme.green, 0.82)
            } else {
                theme.surface_2
            };
            let continue_fg = if can_continue { on_accent() } else { theme.text_secondary };
            let continue_border = if can_continue {
                theme::with_alpha(theme.green, 0.0)
            } else {
                theme.line
            };
            let continue_btn = div()
                .id("chg-flow-continue")
                .flex_1()
                .min_w(px(0.0))
                .h(px(32.0))
                .px(px(12.0))
                .rounded_full()
                .border_1()
                .border_color(continue_border)
                .bg(continue_bg)
                .flex()
                .items_center()
                .justify_center()
                .gap(px(7.0))
                .cursor_pointer()
                .text_size(px(12.0 * scale))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(continue_fg)
                .when(can_continue, |btn| {
                    btn.hover(move |style| style.bg(theme.green).border_color(theme::with_alpha(theme.green, 0.0)))
                })
                .on_click(cx.listener(|view, _ev, _w, cx| {
                    if !view.pending {
                        view.continue_flow(cx);
                    }
                }))
                .child(icon("lucide/check", 14.0, continue_fg))
                .child(continue_label.to_string());
            let abort_btn = div()
                .id("chg-flow-abort")
                .flex_1()
                .min_w(px(0.0))
                .h(px(32.0))
                .px(px(12.0))
                .rounded_full()
                .border_1()
                .border_color(theme::tint(theme.red, 0.4))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(7.0))
                .cursor_pointer()
                .text_size(px(12.0 * scale))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.red)
                .hover(move |style| style.bg(theme::tint(theme.red, 0.12)).border_color(theme.red))
                .on_click(cx.listener(|view, _ev, _w, cx| {
                    if !view.pending {
                        view.abort_flow(cx);
                    }
                }))
                .child(icon("lucide/x", 14.0, theme.red))
                .child(abort_label.to_string());
            box_el = box_el.child(
                div()
                    .flex()
                    .items_stretch()
                    .justify_center()
                    .gap(px(8.0))
                    .p(px(10.0))
                    .px(px(12.0))
                    .child(continue_btn)
                    .child(abort_btn),
            );
            if !rebasing_no_conflicts {
                return box_el;
            }
        }

        // `.cb-toolbar`: MESSAGE label + subject counter.
        box_el = box_el.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .text_size(px(10.0 * scale))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme.text_muted)
                        .child(icon("mage/message-dots", 12.0, theme.text_muted))
                        .child("MESSAGE".to_string()),
                )
                .when(!message_text.is_empty(), |row| {
                    row.child(div().flex_1()).child(
                        div()
                            .text_size(px(10.0 * scale))
                            .text_color(counter_color)
                            .child(format!("{first_line_len} / 72")),
                    )
                }),
        );

        // `.commit-box textarea`: surface-0 field, line border, 5px radius, 8x9 padding.
        box_el = box_el.child(
            div()
                .on_key_down(cx.listener(|view, ev: &KeyDownEvent, _w, cx| {
                    let mods = ev.keystroke.modifiers;
                    if ev.keystroke.key == "enter" && (mods.control || mods.platform) {
                        cx.stop_propagation();
                        view.do_commit(cx, false);
                    }
                }))
                .h(px(summary_height))
                .bg(theme.surface_0)
                .border_1()
                .border_color(theme.line)
                .rounded(px(5.0))
                .p(px(8.0))
                .child(self.message.clone()),
        );

        // `.summary-counter`: AI model name + inline auto-commit mode.
        let accent_for_mode = |mode: &str| -> Hsla {
            if mode == "commit-push" {
                theme.red
            } else if mode == "commit" {
                theme.orange
            } else {
                theme.green
            }
        };
        if self.ai_configured() {
            let mode_now = ui.ai_commit_mode.clone();
            let mode_accent = accent_for_mode(&mode_now);
            let mut model_row = div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .w_full()
                .min_w(px(0.0))
                .text_size(px(11.0 * scale))
                .text_color(theme.text_muted)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .min_w(px(0.0))
                        .flex_1()
                        .opacity(0.9)
                        .child(icon("lucide/sparkles", 12.0, theme::with_alpha(theme.teal, 0.8)))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .child(self.ai_model_label()),
                        ),
                );
            if mode_now != "off" {
                let label = if mode_now == "commit-push" {
                    "Auto Commit & Push"
                } else {
                    "Auto Commit"
                };
                model_row = model_row.child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .child(div().flex_none().size(px(6.0)).rounded_full().bg(mode_accent))
                        .child(
                            div()
                                .text_size(px(11.0 * scale))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(mode_accent)
                                .child(label.to_string()),
                        ),
                );
            }
            if self.generating {
                model_row = model_row.child(
                    div()
                        .flex_none()
                        .text_size(px(11.0 * scale))
                        .text_color(theme.text_muted)
                        .child("Generating…".to_string()),
                );
            }
            box_el = box_el.child(div().flex().items_center().px(px(3.0)).child(model_row));
        }

        // `.commit-actions`: commit-group pill + optional AI group.
        let commit_fg = if commit_disabled {
            theme::with_alpha(theme.green, 0.45)
        } else {
            theme.green
        };
        let push_fg = if commit_disabled {
            theme::with_alpha(theme.red, 0.45)
        } else {
            theme.red
        };
        let commit_btn = div()
            .id("chg-commit")
            .flex_1()
            .min_w(px(0.0))
            .h(px(28.0))
            .px(px(12.0))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .overflow_hidden()
            .cursor_pointer()
            .text_size(px(12.5 * scale))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(commit_fg)
            .when(!commit_disabled, |btn| {
                btn.hover(move |style| style.bg(theme::tint(theme.green, 0.15)))
            })
            .on_click(cx.listener(|view, _ev, _w, cx| view.do_commit(cx, false)))
            .child(icon("lucide/check", 14.0, commit_fg))
            .child(
                if self.pending {
                    "Committing."
                } else {
                    "Commit"
                }
                .to_string(),
            );
        let push_btn = div()
            .id("chg-commit-push")
            .flex_1()
            .min_w(px(0.0))
            .h(px(28.0))
            .px(px(12.0))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .overflow_hidden()
            .cursor_pointer()
            .text_size(px(12.5 * scale))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(push_fg)
            .when(!commit_disabled, |btn| {
                btn.hover(move |style| style.bg(theme::tint(theme.red, 0.14)))
            })
            .on_click(cx.listener(|view, _ev, _w, cx| view.do_commit(cx, true)))
            .child(icon("lucide/arrow-up", 14.0, push_fg))
            .child(
                if self.pending {
                    "Committing."
                } else {
                    "Commit & Push"
                }
                .to_string(),
            );
        let mut group = div()
            .flex_1()
            .min_w(px(0.0))
            .min_h(px(34.0))
            .p(px(2.0))
            .px(px(3.0))
            .rounded_full()
            .bg(theme.surface_2)
            .border_1()
            .border_color(theme.line_soft)
            .flex()
            .items_center()
            .gap(px(2.0))
            .child(commit_btn)
            .child(div().flex_none().w(px(1.0)).h(px(14.0)).bg(theme.line_soft))
            .child(push_btn);
        if rebasing_no_conflicts {
            group = group.child(
                div()
                    .id("chg-amend")
                    .flex_none()
                    .h(px(28.0))
                    .px(px(12.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .text_size(px(12.0 * scale))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text_secondary)
                    .hover(move |style| style.bg(theme.surface_3))
                    .on_click(cx.listener(|view, _ev, _w, cx| view.do_amend(cx)))
                    .child(icon("lucide/rotate-ccw", 14.0, theme.text_secondary))
                    .child("Amend".to_string()),
            );
        }
        let mut actions_row = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .mt(px(2.0))
            .child(group);

        if self.ai_configured() {
            let mode_now = ui.ai_commit_mode.clone();
            let accent = accent_for_mode(&mode_now);
            let ai_disabled = !can_generate && !self.generating;
            let ai_border_base = if self.ai_menu_open {
                theme::mix(theme.line_soft, accent, 0.70)
            } else {
                theme::mix(theme.line_soft, accent, 0.45)
            };
            let robot_btn = div()
                .id("chg-ai")
                .h(px(26.0))
                .px(px(14.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(!ai_disabled, |btn| {
                    btn.hover(move |style| style.bg(theme::tint(accent, 0.18)))
                })
                .on_click(cx.listener(|view, _ev, _w, cx| view.generate(cx)))
                .child(if self.generating {
                    icon("lucide/x", 14.0, theme.red)
                } else {
                    icon("fluent-emoji-flat/robot", 18.0, accent)
                });
            let caret_btn = div()
                .id("chg-ai-caret")
                .size(px(20.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |style| style.bg(theme::tint(accent, 0.18)))
                .on_click(cx.listener(|view, _ev, _w, cx| {
                    view.ai_menu_open = !view.ai_menu_open;
                    cx.notify();
                }))
                .child(icon("lucide/chevron-down", 12.0, accent));
            let mut ai_group = div()
                .relative()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(2.0))
                .p(px(3.0))
                .px(px(4.0))
                .rounded_full()
                .bg(theme::mix(theme.surface_2, accent, 0.10))
                .border_1()
                .border_color(ai_border_base)
                .when(ai_disabled, |g| g.opacity(0.55))
                .child(robot_btn)
                .child(caret_btn);
            if self.ai_menu_open {
                let mut menu = div()
                    .absolute()
                    .occlude()
                    .bottom(px(40.0))
                    .right_0()
                    .min_w(px(168.0))
                    .p(px(5.0))
                    .rounded(px(theme.radius_card))
                    .border_1()
                    .border_color(theme.line_soft)
                    .bg(theme.surface_2)
                    .shadow(vec![gpui::BoxShadow::new(px(0.0), px(18.0), theme.shadow).blur_radius(px(50.0))])
                    .flex()
                    .flex_col();
                for (value, label) in [
                    ("off", "Generate Only"),
                    ("commit", "Auto Commit"),
                    ("commit-push", "Auto Commit & Push"),
                ] {
                    let active = mode_now == value;
                    let value_owned = value.to_string();
                    menu = menu.child(
                        div()
                            .id(SharedString::from(format!("chg-ai-mode-{value}")))
                            .h(px(28.0))
                            .px(px(10.0))
                            .py(px(7.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .cursor_pointer()
                            .text_size(px(11.5 * scale))
                            .text_color(if active { accent } else { theme.text_secondary })
                            .when(active, |item| item.bg(theme::tint(accent, 0.12)))
                            .hover(move |style| style.bg(theme.surface_hover))
                            .on_click(cx.listener({
                                let value_owned = value_owned.clone();
                                move |view, _ev, _w, cx| {
                                    cx.stop_propagation();
                                    view.ui.update(cx, |ui, _| {
                                        ui.ai_commit_mode = value_owned.clone();
                                        ui.save();
                                    });
                                    view.ai_menu_open = false;
                                    cx.notify();
                                }
                            }))
                            .child(if active {
                                icon("lucide/check", 13.0, accent).into_any_element()
                            } else {
                                div()
                                    .flex_none()
                                    .size(px(6.0))
                                    .rounded_full()
                                    .border_1()
                                    .border_color(theme.text_muted)
                                    .into_any_element()
                            })
                            .child(label.to_string()),
                    );
                }
                ai_group = ai_group.child(menu);
            }
            actions_row = actions_row.child(ai_group);
        }

        box_el.child(actions_row)
    }

    fn details_header(
        &self,
        cx: &mut Context<Self>,
        theme: &Theme,
        scale: f32,
        title: &str,
        close_id: &'static str,
        on_close: impl Fn(&mut ChangesPanel, &ClickEvent, &mut Window, &mut Context<ChangesPanel>) + 'static,
    ) -> Div {
        let flat = self.ui.read(cx).file_view_mode == "flat";
        let view_icon = if flat {
            "lucide/folder-tree"
        } else {
            "lucide/list"
        };
        let tree_btn = file_mode_button(
            cx,
            format!("{close_id}-view"),
            "chg-fmc-view-d",
            view_icon,
            theme.text_muted,
            theme.text,
            theme::with_alpha(theme.surface_2, 0.0),
            theme.surface_hover,
            |view, _ev, _w, cx| {
                view.ui.update(cx, |ui, _| {
                    ui.file_view_mode = if ui.file_view_mode == "tree" {
                        "flat".to_string()
                    } else {
                        "tree".to_string()
                    };
                    ui.save();
                });
                cx.notify();
            },
        );
        let close_btn = file_mode_button(
            cx,
            close_id.to_string(),
            "chg-fmc-close-d",
            "lucide/x",
            theme.red,
            theme.red,
            theme::with_alpha(theme.surface_2, 0.0),
            theme::tint(theme.red, 0.14),
            on_close,
        );
        div()
            .h(px(38.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .flex_none()
            .bg(theme::mix(theme.surface_0, theme.green, 0.26))
            .border_b_1()
            .border_color(theme::tint(theme.green, 0.45))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(icon("icon-park-outline/change", 16.0, theme.green))
                    .child(
                        div()
                            .text_size(px(12.0 * scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.green)
                            .child(title.to_string()),
                    ),
            )
            .child(div().flex_1())
            .child(
                file_view_controls(theme)
                    .child(tree_btn)
                    .child(file_controls_divider(theme))
                    .child(close_btn),
            )
    }

    /// Read-only `.commit-box` of commit/stash details: meta pill row + dashed readonly message box.
    fn details_commit_box(
        &self,
        cx: &mut Context<Self>,
        theme: &Theme,
        scale: f32,
        summary_height: f32,
        meta: Option<String>,
        hash: String,
    ) -> Div {
        let mut meta_row = div().flex().items_center().justify_between().gap(px(8.0));
        if let Some(text) = meta.filter(|t| !t.is_empty()) {
            meta_row = meta_row.child(
                div()
                    .px(px(8.0))
                    .py(px(2.0))
                    .rounded_full()
                    .bg(theme.surface_2)
                    .border_1()
                    .border_color(theme.line_soft)
                    .text_size(px(10.5 * scale))
                    .text_color(theme.text_secondary)
                    .child(text),
            );
        }
        if !hash.is_empty() {
            let full_hash = hash.clone();
            let feedback = self.feedback.clone();
            let short: String = hash.chars().take(7).collect();
            meta_row = meta_row.child(
                div()
                    .id("commit-hash-chip")
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .px(px(8.0))
                    .py(px(2.0))
                    .rounded_full()
                    .bg(theme.surface_2)
                    .border_1()
                    .border_color(theme.line_soft)
                    .font(theme.mono_font())
                    .text_size(px(10.5 * scale))
                    .text_color(theme.text_secondary)
                    .cursor_pointer()
                    .hover(move |style| {
                        style
                            .bg(theme::tint(theme.teal, 0.08))
                            .border_color(theme.teal)
                            .text_color(theme.text)
                    })
                    .on_click(cx.listener(move |_view, _ev, _w, cx| {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(full_hash.clone()));
                        let _ = feedback.update(cx, |feedback, _| {
                            feedback.notify("Hash copied", Some(ToastKind::Success));
                        });
                    }))
                    .child(icon("lucide/copy", 10.0, theme.text_secondary))
                    .child(short),
            );
        }
        div()
            .flex_none()
            .border_t_1()
            .border_color(theme.line_soft)
            .bg(theme::tint(theme.surface_0, 0.62))
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(meta_row)
            .child(
                div()
                    .h(px(summary_height))
                    .bg(theme::with_alpha(theme.surface_1, 0.0))
                    .border_1()
                    .border_dashed()
                    .border_color(theme.line)
                    .rounded(px(5.0))
                    .p(px(8.0))
                    .text_size(px(13.0 * scale))
                    .text_color(theme.text_secondary)
                    .child(self.summary.clone()),
            )
    }

    fn render_stash_mode(&mut self, cx: &mut Context<Self>, theme: &Theme, ui: &UiSettings, scale: f32) -> Div {
        let Some(stash) = self.stash_view.clone() else {
            return div();
        };
        let flat = ui.file_view_mode == "flat";
        let summary_height = ui.summary_height;
        let root = div()
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(theme.surface_1)
            .font(theme.ui_font())
            .text_size(px(13.0 * scale))
            .text_color(theme.text)
            .child(self.details_header(cx, theme, scale, "Stash Changes", "chg-close-stash", |view, _ev, _w, cx| {
                view.stash_view = None;
                view.stash_files = Arc::from([]);
                cx.notify();
            }));
        let files = self.stash_files.clone();
        let file_map: HashMap<String, cano_core::git::diff::CommitFile> =
            files.iter().map(|f| (f.path.clone(), f.clone())).collect();
        let paths: Vec<String> = files.iter().map(|f| f.path.clone()).collect();
        let mut dirs = Vec::new();
        if !flat {
            dir_paths(&build_tree(&paths), &mut dirs);
        }
        let additions: u64 = files.iter().map(|f| f.additions as u64).sum();
        let deletions: u64 = files.iter().map(|f| f.deletions as u64).sum();
        let mut header_trailing: Vec<AnyElement> = Vec::new();
        if additions > 0 || deletions > 0 {
            header_trailing.push(commit_totals(theme, scale, additions, deletions));
        }
        let mut body: Vec<AnyElement> = Vec::new();
        if self.stash_loading && files.is_empty() {
            body.push(group_empty(theme, scale, "Loading stash files…"));
        }
        for row in make_rows(&paths, "stash", &self.collapsed, flat) {
            if row.is_dir {
                body.push(self.dir_row(cx, theme, scale, "stash", &row, Vec::new()).into_any_element());
            } else if let Some(file) = file_map.get(&row.path) {
                let tail = file_stats_tail(theme, scale, file.additions, file.deletions);
                body.push(
                    self.file_row(
                        cx,
                        theme,
                        scale,
                        "chg-stash-file",
                        &row,
                        &file.status,
                        file.status == "D",
                        vec![tail],
                        RowClick::Stash { hash: stash.hash.clone() },
                    )
                    .into_any_element(),
                );
            }
        }
        if files.is_empty() && !self.stash_loading {
            body.push(group_empty(theme, scale, "No changed files"));
        }
        root.child(
            div()
                .id("stash-files")
                .flex_1()
                .min_h_0()
                .pt(px(6.0))
                .bg(theme::mix(theme.surface_1, theme.green, 0.08))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .child(
                    self.group_header(
                        cx,
                        theme,
                        scale,
                        "Changed files",
                        files.len(),
                        Some("stash"),
                        &dirs,
                        flat,
                        false,
                        header_trailing,
                    ),
                )
                .children(body),
        )
        .child(self.details_commit_box(
            cx,
            theme,
            scale,
            summary_height,
            Some(format_commit_date(&stash.date)),
            stash.hash.clone(),
        ))
    }

    fn render_commit_mode(&mut self, cx: &mut Context<Self>, theme: &Theme, ui: &UiSettings, scale: f32) -> Div {
        let summary_height = ui.summary_height;
        let details = self.selected_details(cx);
        let flat = ui.file_view_mode == "flat";
        let root = div()
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(theme.surface_1)
            .font(theme.ui_font())
            .text_size(px(13.0 * scale))
            .text_color(theme.text)
            .child(self.details_header(cx, theme, scale, "Committed History", "chg-close-commit", |view, _ev, _w, cx| {
                view.repos.update(cx, |repos, _| repos.graph.selected_hash = None);
                cx.notify();
            }));
        let Some(details) = details else {
            return root.child(group_empty(theme, scale, "Loading commit…"));
        };
        let full_hash = details.hash.clone();
        let file_map: HashMap<String, cano_core::git::diff::CommitFile> =
            details.files.iter().map(|f| (f.path.clone(), f.clone())).collect();
        let paths: Vec<String> = details.files.iter().map(|f| f.path.clone()).collect();
        let mut dirs = Vec::new();
        if !flat {
            dir_paths(&build_tree(&paths), &mut dirs);
        }
        let additions: u64 = details.files.iter().map(|f| f.additions as u64).sum();
        let deletions: u64 = details.files.iter().map(|f| f.deletions as u64).sum();
        let mut header_trailing: Vec<AnyElement> = Vec::new();
        if additions > 0 || deletions > 0 {
            header_trailing.push(commit_totals(theme, scale, additions, deletions));
        }
        let mut file_rows: Vec<AnyElement> = Vec::new();
        for row in make_rows(&paths, "commit", &self.collapsed, flat) {
            if row.is_dir {
                file_rows.push(self.dir_row(cx, theme, scale, "commit", &row, Vec::new()).into_any_element());
            } else if let Some(file) = file_map.get(&row.path) {
                let tail = file_stats_tail(theme, scale, file.additions, file.deletions);
                file_rows.push(
                    self.file_row(
                        cx,
                        theme,
                        scale,
                        "chg-commit-file",
                        &row,
                        &file.status,
                        file.status == "D",
                        vec![tail],
                        RowClick::Commit { hash: details.hash.clone() },
                    )
                    .into_any_element(),
                );
            }
        }
        if details.files.is_empty() {
            file_rows.push(group_empty(theme, scale, "No changed files"));
        }
        let meta = format!("{} · {}", details.author, format_commit_date(&details.date));
        root.child(
            div()
                .id("commit-files")
                .flex_1()
                .min_h_0()
                .pt(px(6.0))
                .bg(theme::mix(theme.surface_1, theme.green, 0.08))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .child(
                    self.group_header(
                        cx,
                        theme,
                        scale,
                        "Changed files",
                        details.files.len(),
                        Some("commit"),
                        &dirs,
                        flat,
                        false,
                        header_trailing,
                    ),
                )
                .children(file_rows),
        )
        .child(self.details_commit_box(cx, theme, scale, summary_height, Some(meta), full_hash))
    }

    fn selected_details(&self, cx: &Context<Self>) -> Option<Arc<CommitDetails>> {
        let repos = self.repos.read(cx);
        let hash = repos.graph.selected_hash.clone()?;
        repos.details_cached(&hash)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, staged: &str, unstaged: &str) -> FileEntry {
        FileEntry {
            path: path.to_string(),
            staged: staged.to_string(),
            unstaged: unstaged.to_string(),
        }
    }

    #[test]
    fn groups_match_the_vue_rules() {
        let files = vec![
            entry("staged.txt", "M", " "),
            entry("both.txt", "M", "M"), // MM lands in Staged only (Vue rule)
            entry("unstaged.txt", " ", "M"),
            entry("new.txt", "A", "?"), // untracked (core maps it to staged A + unstaged ?)
            entry("conf.txt", "U", "U"),
            entry("added-unstaged.txt", " ", "D"),
        ];
        let g = group_files(&files);
        fn names(v: &[FileEntry]) -> Vec<&str> {
            v.iter().map(|f| f.path.as_str()).collect()
        }
        assert_eq!(names(&g.staged), ["staged.txt", "both.txt"]);
        assert_eq!(names(&g.unstaged), ["unstaged.txt", "added-unstaged.txt"]);
        assert_eq!(names(&g.untracked), ["new.txt"]);
        assert_eq!(names(&g.conflicted), ["conf.txt"]);
    }

    #[test]
    fn tree_sorts_folders_first_and_counts_recursively() {
        let paths: Vec<String> = ["b/y.txt", "a/x.txt", "b/c/z.txt", "top.txt"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let tree = build_tree(&paths);
        let names: Vec<&str> = tree.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["a", "b", "top.txt"]);
        let rows = make_rows(&paths, "g", &HashSet::new(), false);
        let row_names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(row_names, ["a", "x.txt", "b", "c", "z.txt", "y.txt", "top.txt"]);
        assert_eq!(rows[2].count, 2); // b: y.txt + c/z.txt
        assert_eq!(rows[3].depth, 1);
    }

    #[test]
    fn collapsed_group_hides_children_and_groups_fold_independently() {
        let paths: Vec<String> = ["a/x.txt", "a/y.txt"].iter().map(|s| s.to_string()).collect();
        let mut collapsed = HashSet::new();
        collapsed.insert("staged:a".to_string());
        let rows = make_rows(&paths, "staged", &collapsed, false);
        assert_eq!(rows.len(), 1);
        // The same folder in another group stays expanded.
        let other = make_rows(&paths, "unstaged", &collapsed, false);
        assert_eq!(other.len(), 3);
        // Flat mode ignores folds entirely.
        let flat = make_rows(&paths, "staged", &collapsed, true);
        assert_eq!(flat.len(), 2);
        assert_eq!(flat[0].name, "a/x.txt");
    }

    #[test]
    fn trailing_slash_folders_stay_leaves() {
        let paths = vec!["node_modules/".to_string(), "src/main.rs".to_string()];
        let rows = make_rows(&paths, "ignored", &HashSet::new(), false);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].name, "node_modules/");
        assert!(!rows[0].is_dir);
        assert!(rows[1].is_dir);
    }
}

/// `6000` → `6,000`, like the Vue panel's `toLocaleString()` on line counts.
fn group_thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

#[cfg(test)]
mod group_thousands_tests {
    use super::group_thousands;

    #[test]
    fn inserts_commas_every_three_digits() {
        assert_eq!(group_thousands(0), "0");
        assert_eq!(group_thousands(999), "999");
        assert_eq!(group_thousands(6000), "6,000");
        assert_eq!(group_thousands(1234567), "1,234,567");
    }
}
