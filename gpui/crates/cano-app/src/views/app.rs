//! The app shell (plan §6.1): tab bar with workspace switcher and repo tabs, the empty state (design 7A),
//! and the feedback surfaces (toasts, error/confirm/prompt dialogs) rendered from the `Feedback` entity.
//! The center columns (graph/changes/terminal) land in Phases 2/3/6.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use gpui::prelude::*;
use gpui::{
    ClickEvent, Context, Div, Entity, Focusable, Hsla, IntoElement, KeyDownEvent, PathPromptOptions,
    Render, SharedString, Window, div, img, px,
};

use cano_core::state::AppState as CoreState;
use cano_core::watcher::{Source, WatchEvent};

use super::actions::*;
use super::blame::BlameModal;
use super::changes::ChangesPanel;
use super::conflict::ConflictView;
use super::diff::DiffView;
use super::graph::GraphView;
use super::history::FileHistoryModal;
use super::ops::{self, OpDeps};
use super::panel_layout::{
    RIGHT_PANEL_MAX_WIDTH, RIGHT_PANEL_MIN_WIDTH, SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH, compute_panel_widths,
};
use super::preview::FilePreview;
use super::sidebar::SidebarView;
use crate::runtime;
use crate::state::feedback::{ConfirmAction, Feedback, PromptAction, PromptRequest, ToastKind};
use crate::state::repo::RepoStore;
use crate::state::shortcuts::{self, ShortcutPlatform};
use crate::state::terminal::TerminalsStore;
use crate::state::ui::UiSettings;
use crate::state::workspace::Workspaces;
use crate::state::feedback::SettingsTabKind;
use crate::theme::{self, Theme};
use crate::ui::icon::{LOGO_PATH, icon};
use crate::ui::menu::{ContextMenu, MenuEntry, MenuHeader, MenuItem, MenuState, MenuTone};
use crate::ui::text_input::TextInput;

pub struct RootDeps {
    pub ui: Entity<UiSettings>,
    pub workspaces: Entity<Workspaces>,
    pub repos: Entity<RepoStore>,
    pub feedback: Entity<Feedback>,
    pub graph: Entity<GraphView>,
    pub changes: Entity<ChangesPanel>,
    pub sidebar: Entity<SidebarView>,
    pub conflict: Entity<ConflictView>,
    pub menu: Entity<ContextMenu>,
    pub terminals: Entity<TerminalsStore>,
    pub settings: Entity<super::settings::SettingsModal>,
    pub graph_settings: Entity<super::graph_settings::GraphSettingsModal>,
    pub reflog: Entity<super::reflog::ReflogModal>,
    pub squash: Entity<super::squash::SquashModal>,
    pub palette: Entity<super::palette::CommandPalette>,
    pub rebase: Entity<super::rebase::RebaseEditor>,
    pub changelog: Entity<super::changelog::ChangelogModal>,
    pub updater: Entity<crate::state::updater::UpdaterStore>,
    pub diff: Entity<DiffView>,
    pub preview: Entity<FilePreview>,
    pub blame: Entity<BlameModal>,
    pub history: Entity<FileHistoryModal>,
    pub core: Arc<CoreState>,
    pub data_dir: PathBuf,
    pub watcher_events: UnboundedReceiver<WatchEvent>,
    /// Repo paths from the restored workspace session to open at startup.
    pub restore_paths: Vec<String>,
    pub restore_active: usize,
}

pub struct RootView {
    ui: Entity<UiSettings>,
    workspaces: Entity<Workspaces>,
    repos: Entity<RepoStore>,
    feedback: Entity<Feedback>,
    graph: Entity<GraphView>,
    changes: Entity<ChangesPanel>,
    sidebar: Entity<SidebarView>,
    conflict: Entity<ConflictView>,
    menu: Entity<ContextMenu>,
    terminals: Entity<TerminalsStore>,
    settings: Entity<super::settings::SettingsModal>,
    graph_settings: Entity<super::graph_settings::GraphSettingsModal>,
    reflog: Entity<super::reflog::ReflogModal>,
    squash: Entity<super::squash::SquashModal>,
    palette: Entity<super::palette::CommandPalette>,
    rebase: Entity<super::rebase::RebaseEditor>,
    changelog: Entity<super::changelog::ChangelogModal>,
    updater: Entity<crate::state::updater::UpdaterStore>,
    pending_activate_path: Option<String>,
    diff: Entity<DiffView>,
    preview: Entity<FilePreview>,
    blame: Entity<BlameModal>,
    history: Entity<FileHistoryModal>,
    core: Arc<CoreState>,
    data_dir: PathBuf,
    workspace_menu_open: bool,
    /// Sidebar / Changes splitter drag in progress (App.vue `beginResize`).
    panel_resize: Option<PanelResize>,
    open_menu_open: bool,
    prompt_input: Entity<TextInput>,
    clone_open: bool,
    clone_url: Entity<TextInput>,
    clone_dest: Option<PathBuf>,
    clone_busy: bool,
    shortcuts_open: bool,
    /// Set by the SearchCommits action; the graph (Phase 2) focuses its search box when it sees this.
    pub search_focus_requested: bool,
    restore_active: Option<usize>,
    restore_pending: usize,
    /// Bumped by `.git` watcher events; Phase 2's graph reloads when it changes.
    pub graph_dirty: u64,
    root_focus: gpui::FocusHandle,
    root_focused: bool,
}

impl RootView {
    pub fn new(cx: &mut Context<Self>, deps: RootDeps) -> Self {
        let prompt_input = cx.new(|cx| TextInput::new(cx, "", String::new(), false));
        let clone_url = cx.new(|cx| {
            TextInput::new(
                cx,
                "https://github.com/owner/repo.git",
                String::new(),
                false,
            )
        });
        let restore_paths = deps.restore_paths.clone();
        cx.observe(&deps.repos, |_, _, cx| cx.notify()).detach();
        cx.observe(&deps.sidebar, |_, _, cx| cx.notify()).detach();
        cx.observe(&deps.conflict, |_, _, cx| cx.notify()).detach();
        cx.observe(&deps.menu, |_, _, cx| cx.notify()).detach();
        cx.observe(&deps.terminals, |_, _, cx| cx.notify()).detach();
        cx.observe(&deps.settings, |_, _, cx| cx.notify()).detach();
        cx.observe(&deps.graph_settings, |_, _, cx| cx.notify()).detach();
        cx.observe(&deps.reflog, |_, _, cx| cx.notify()).detach();
        cx.observe(&deps.squash, |_, _, cx| cx.notify()).detach();
        cx.observe(&deps.palette, |_, _, cx| cx.notify()).detach();
        cx.observe(&deps.rebase, |_, _, cx| cx.notify()).detach();
        cx.observe(&deps.changelog, |_, _, cx| cx.notify()).detach();
        cx.observe(&deps.updater, |_, _, cx| cx.notify()).detach();
        // Palette callbacks that need the root view (pickers, prompts, workspace switches).
        {
            let root_entity = cx.entity();
            let re = root_entity.clone();
            deps.palette.update(cx, |palette, _| {
                palette.on_open_repo = Some(std::rc::Rc::new(move |window, cx| {
                    let _ = re.update(cx, |root, cx| root.pick_and_open(cx));
                    let _ = window;
                }));
                let re2 = root_entity.clone();
                palette.on_ask_prompt = Some(std::rc::Rc::new(move |request, window, cx| {
                    let _ = re2.update(cx, |root, cx| root.ask_prompt(request, window, cx));
                }));
                let re3 = root_entity.clone();
                palette.on_switch_workspace = Some(std::rc::Rc::new(move |name, _window, cx| {
                    let _ = re3.update(cx, |root, cx| root.switch_workspace(name, cx));
                }));
                let re4 = root_entity.clone();
                palette.on_open_repo_in_workspace = Some(std::rc::Rc::new(move |ws_name, path, _window, cx| {
                    let _ = re4.update(cx, |root, cx| {
                        root.pending_activate_path = Some(path);
                        root.switch_workspace(ws_name, cx);
                    });
                }));
                let re5 = root_entity.clone();
                palette.on_activate_repo_tab = Some(std::rc::Rc::new(move |idx, _window, cx| {
                    let _ = re5.update(cx, |root, cx| {
                        root.repos.update(cx, |repos, _| repos.select_tab(idx));
                        root.persist_session(cx);
                        root.ensure_graph_log(cx);
                        cx.notify();
                    });
                }));
            });
        }
        // The Shortcuts tab's "All shortcuts" button opens the standalone modal.
        {
            let root_entity = cx.entity();
            deps.settings.update(cx, |modal, _| {
                modal.on_show_shortcuts = Some(std::rc::Rc::new(move |_window, cx| {
                    let _ = root_entity.update(cx, |root, cx| {
                        root.shortcuts_open = true;
                        cx.notify();
                    });
                }));
            });
        }
        // Settings → General → Updates: "What's new" opens the changelog modal.
        {
            let root_entity = cx.entity();
            deps.settings.update(cx, |modal, _| {
                modal.on_show_changelog = Some(std::rc::Rc::new(move |window, cx| {
                    let _ = root_entity.update(cx, |root, cx| {
                        let target = root.changelog.clone();
                        target.update(cx, |m, cx| m.open(window, cx));
                        cx.notify();
                    });
                }));
            });
        }
        // Sidebar REMOTE-gear deep-links straight to Settings → Remotes.
        {
            let root_entity = cx.entity();
            deps.sidebar.update(cx, |sidebar, _| {
                sidebar.on_settings = Some(std::rc::Rc::new(move |tab, window, cx| {
                    let _ = root_entity.update(cx, |root, cx| {
                        root.open_settings_tab(tab, window, cx);
                    });
                }));
            });
        }
        cx.observe(&deps.diff, |_, _, cx| cx.notify()).detach();
        cx.observe(&deps.preview, |_, _, cx| cx.notify()).detach();
        cx.observe(&deps.blame, |_, _, cx| cx.notify()).detach();
        cx.observe(&deps.history, |_, _, cx| cx.notify()).detach();
        let mut view = RootView {
            ui: deps.ui,
            workspaces: deps.workspaces,
            repos: deps.repos,
            feedback: deps.feedback,
            graph: deps.graph,
            changes: deps.changes,
            sidebar: deps.sidebar,
            conflict: deps.conflict,
            menu: deps.menu,
            terminals: deps.terminals,
            settings: deps.settings,
            graph_settings: deps.graph_settings,
            reflog: deps.reflog,
            squash: deps.squash,
            palette: deps.palette,
            rebase: deps.rebase,
            changelog: deps.changelog,
            updater: deps.updater,
            pending_activate_path: None,
            diff: deps.diff,
            preview: deps.preview,
            blame: deps.blame,
            history: deps.history,
            core: deps.core,
            data_dir: deps.data_dir,
            workspace_menu_open: false,
            panel_resize: None,
            open_menu_open: false,
            prompt_input,
            clone_open: false,
            clone_url,
            clone_dest: None,
            clone_busy: false,
            shortcuts_open: false,
            search_focus_requested: false,
            restore_active: if restore_paths.is_empty() {
                None
            } else {
                Some(deps.restore_active)
            },
            restore_pending: restore_paths.len(),
            graph_dirty: 0,
            root_focus: cx.focus_handle(),
            root_focused: false,
        };

        // Watcher events -> status refresh of the active repo (dedupe/level rules refine in Phase 2).
        let mut events = deps.watcher_events;
        cx.spawn(async move |this, cx| {
            while let Some(event) = events.next().await {
                if this
                    .update(cx, |view, cx| view.on_watcher_event(event, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        // Update schedule (App.vue rule): one silent check 30s after launch,
        // then every `ui.updateCheckHours` (0 = manual only — the loop still
        // wakes hourly just to re-read the setting).
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(30)).await;
            let _ = this.update(cx, |view, cx| {
                view.updater.update(cx, |store, cx| store.check(false, cx));
            });
            loop {
                let hours = match this.update(cx, |view, cx| view.ui.read(cx).update_check_hours) {
                    Ok(h) => h,
                    Err(_) => break,
                };
                let secs = if hours > 0 { hours as u64 * 3600 } else { 3600 };
                cx.background_executor().timer(Duration::from_secs(secs)).await;
                if hours > 0 {
                    let _ = this.update(cx, |view, cx| {
                        view.updater.update(cx, |store, cx| store.check(false, cx));
                    });
                }
            }
        })
        .detach();

        for path in restore_paths {
            view.open_path(path, false, cx);
        }
        view
    }

    fn busy(&self, cx: &Context<Self>) -> bool {
        self.feedback.read(cx).busy
    }

    fn ensure_graph_log(&self, cx: &mut Context<Self>) {
        let graph = self.graph.clone();
        graph.update(cx, |graph, cx| graph.ensure_log_loaded(cx));
    }

    fn persist_session(&self, cx: &mut Context<Self>) {
        let session = self.repos.read(cx).session();
        let active = self.workspaces.read(cx).active.clone();
        self.workspaces
            .update(cx, |workspaces, _| workspaces.set_session(&active, session));
    }

    fn note_restore_done(&mut self, cx: &mut Context<Self>) {
        if self.restore_pending > 0 {
            self.restore_pending -= 1;
        }
        if self.restore_pending == 0 {
            if let Some(idx) = self.restore_active.take() {
                self.repos.update(cx, |repos, _| repos.select_tab(idx));
                self.persist_session(cx);
                self.ensure_graph_log(cx);
            }
            // Palette cross-workspace pick: land on the requested repo tab.
            if let Some(path) = self.pending_activate_path.take() {
                let idx = self.repos.read(cx).tabs.iter().position(|t| t.path == path);
                if let Some(idx) = idx {
                    self.repos.update(cx, |repos, _| repos.select_tab(idx));
                    self.persist_session(cx);
                    self.ensure_graph_log(cx);
                }
            }
        }
    }

    /// Opens a repo through `cano-core` (`open_on_core` on the tokio bridge) and folds the result into the tabs.
    fn open_path(&mut self, dir: String, activate: bool, cx: &mut Context<Self>) {
        self.repos.update(cx, |repos, _| repos.loading = true);
        cx.notify();
        let rx = runtime::core_task(RepoStore::open_on_core(self.core.clone(), dir));
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                match result {
                    Ok(Ok(status)) => {
                        view.repos.update(cx, |repos, _| {
                            if activate {
                                repos.apply_opened(status);
                            } else {
                                repos.apply_opened_inactive(status);
                            }
                        });
                        if activate {
                            view.persist_session(cx);
                        } else {
                            view.note_restore_done(cx);
                        }
                        view.ensure_graph_log(cx);
                    }
                    Ok(Err(e)) => {
                        view.repos.update(cx, |repos, _| repos.loading = false);
                        view.feedback
                            .update(cx, |feedback, _| feedback.notify_error(e));
                        if !activate {
                            view.note_restore_done(cx);
                        }
                    }
                    Err(_) => {
                        // The sender was dropped (view gone); nothing to apply.
                        view.repos.update(cx, |repos, _| repos.loading = false);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn pick_and_open(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open repository".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                if let Some(path) = paths.first() {
                    let dir = path.to_string_lossy().into_owned();
                    let _ = this.update(cx, |view, cx| view.open_path(dir, true, cx));
                }
            }
        })
        .detach();
    }

    fn on_watcher_event(&mut self, event: WatchEvent, cx: &mut Context<Self>) {
        if event.source == Source::Git {
            self.graph_dirty += 1;
        }
        let Some(active_path) = self.repos.read(cx).active_path() else {
            return;
        };
        if active_path != event.dir {
            return;
        }
        if event.source == Source::Git {
            // Refs/HEAD moved: reload the log (sameLog dedupes unchanged results in the store).
            let graph = self.graph.clone();
            graph.update(cx, |graph, cx| graph.refresh_log(cx));
        }
        let dir = event.dir.clone();
        let rx = runtime::core_task(async move { cano_core::git::status::status_for(&dir).await });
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

    /// Shows a toast and schedules its auto-dismiss (pause-on-hover is a Phase 7 refinement with the toast UI).
    fn toast(&self, cx: &mut Context<Self>, message: String, kind: Option<ToastKind>) {
        let duration_sec = self.ui.read(cx).toast_duration_sec.max(1) as u64;
        let (id, generation) = self.feedback.update(cx, |feedback, _| {
            let id = feedback.notify(message, kind);
            let generation = feedback
                .toasts
                .iter()
                .find(|t| t.id == id)
                .map(|t| t.generation)
                .unwrap_or(0);
            (id, generation)
        });
        if id > 0 {
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_secs(duration_sec))
                    .await;
                let _ = this.update(cx, |view, cx| {
                    view.feedback.update(cx, |feedback, _| {
                        feedback.dismiss_if_generation(id, generation)
                    });
                    cx.notify();
                });
            })
            .detach();
        }
        cx.notify();
    }

    fn error(&self, cx: &mut Context<Self>, message: String) {
        self.feedback
            .update(cx, |feedback, _| feedback.notify_error(message));
        cx.notify();
    }

    fn switch_workspace(&mut self, name: String, cx: &mut Context<Self>) {
        let current = self.workspaces.read(cx).active.clone();
        if current == name {
            self.workspace_menu_open = false;
            cx.notify();
            return;
        }
        self.persist_session(cx);
        self.workspaces
            .update(cx, |workspaces, _| workspaces.select(&name));
        // Close every tab of the old workspace WITHOUT touching terminal shells (Phase 6: shells are keyed by
        // repo path and survive workspace switches; only their git instances recycle, here the watcher).
        let old_paths: Vec<String> = self
            .repos
            .read(cx)
            .tabs
            .iter()
            .map(|t| t.path.clone())
            .collect();
        for path in old_paths {
            self.repos.update(cx, |repos, _| repos.close_path(&path));
        }
        let session = self
            .workspaces
            .read(cx)
            .session(&name)
            .cloned()
            .unwrap_or_else(|| crate::state::workspace::WorkspaceSession::default());
        self.workspace_menu_open = false;
        self.repos
            .update(cx, |repos, _| repos.restore_session(&session));
        self.restore_active = if session.paths.is_empty() {
            None
        } else {
            Some(session.active.min(session.paths.len().saturating_sub(1)))
        };
        self.restore_pending = session.paths.len();
        for path in &session.paths {
            self.open_path(path.clone(), false, cx);
        }
        self.ensure_graph_log(cx);
        cx.notify();
    }

    fn ask_prompt(&mut self, request: PromptRequest, window: &mut Window, cx: &mut Context<Self>) {
        let initial = request.initial.clone();
        let placeholder = request.placeholder.clone();
        self.prompt_input = cx.new(|cx| TextInput::new(cx, placeholder, initial, false));
        self.feedback
            .update(cx, |feedback, _| feedback.ask_prompt(request));
        let handle = self.prompt_input.focus_handle(cx);
        window.focus(&handle, cx);
        cx.notify();
    }

    // ---- action handlers ----

    fn on_open_repo(&mut self, _: &OpenRepo, _window: &mut Window, cx: &mut Context<Self>) {
        if self.busy(cx) {
            return;
        }
        self.open_menu_open = false;
        self.pick_and_open(cx);
    }

    fn on_clone_repo(&mut self, _: &CloneRepo, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy(cx) {
            return;
        }
        self.open_menu_open = false;
        self.clone_open = true;
        let input = self.clone_url.clone();
        input.update(cx, |input, cx| input.set_value(String::new(), window, cx));
        let handle = self.clone_url.focus_handle(cx);
        window.focus(&handle, cx);
        cx.notify();
    }

    fn on_close_tab(&mut self, _: &CloseTab, window: &mut Window, cx: &mut Context<Self>) {
        // While the keyboard is inside a terminal panel, Ctrl+W closes that
        // terminal's active tab (same confirm as its ✕) instead of the repo tab.
        if let Some((repo, terminal_id)) = self.terminals.read(cx).terminal_focused(window, cx) {
            self.feedback.update(cx, |feedback, _| {
                feedback.ask_confirm(
                    "Close this terminal? Its shell will be ended.",
                    "Close",
                    ConfirmAction::KillTerminalTab { repo, terminal_id },
                )
            });
            cx.notify();
            return;
        }
        let Some(tab) = self.repos.read(cx).active_tab().cloned() else {
            return;
        };
        self.feedback.update(cx, |feedback, _| {
            feedback.ask_confirm(
                format!("Close repository \"{}\"?", tab.name),
                "Close",
                ConfirmAction::CloseRepoTab(tab.path.clone()),
            )
        });
        cx.notify();
    }

    fn on_toggle_mini_sidebar(
        &mut self,
        _: &ToggleMiniSidebar,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // While the terminal panel has focus Ctrl+B belongs to the shell
        // (readline backward-char / tmux prefix) — the view writes ^B itself.
        if self.terminals.read(cx).terminal_focused(window, cx).is_some() {
            return;
        }
        self.ui.update(cx, |ui, _| {
            ui.sidebar_mini = !ui.sidebar_mini;
            ui.save();
        });
        cx.notify();
    }

    fn on_search_commits(
        &mut self,
        _: &SearchCommits,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy(cx) || self.repos.read(cx).active_path().is_none() {
            return;
        }
        // Ctrl+F belongs to the diff's find while a diff overlay is open.
        if self.diff.read(cx).is_open() {
            let diff = self.diff.clone();
            diff.update(cx, |view, cx| view.open_find(window, cx));
            return;
        }
        self.search_focus_requested = true;
        let graph = self.graph.clone();
        graph.update(cx, |graph, cx| graph.focus_search(window, cx));
        cx.notify();
    }

    fn on_open_settings(&mut self, _: &OpenSettings, window: &mut Window, cx: &mut Context<Self>) {
        if !self.busy(cx) {
            self.open_settings_tab(SettingsTabKind::General, window, cx);
        }
    }

    pub(crate) fn open_settings_tab(&mut self, tab: SettingsTabKind, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.settings.clone();
        settings.update(cx, |modal, cx| modal.open_tab(tab, window, cx));
    }

    fn on_command_palette(
        &mut self,
        _: &CommandPalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.busy(cx) {
            let palette = self.palette.clone();
            palette.update(cx, |p, cx| p.open(window, cx));
        }
    }

    fn on_show_shortcuts(
        &mut self,
        _: &ShowShortcuts,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.shortcuts_open = true;
        cx.notify();
    }

    fn on_zoom_in(&mut self, _: &ZoomIn, _window: &mut Window, cx: &mut Context<Self>) {
        self.ui.update(cx, |ui, _| ui.step_zoom(1));
        cx.notify();
    }

    fn on_zoom_out(&mut self, _: &ZoomOut, _window: &mut Window, cx: &mut Context<Self>) {
        self.ui.update(cx, |ui, _| ui.step_zoom(-1));
        cx.notify();
    }

    fn on_zoom_reset(&mut self, _: &ZoomReset, _window: &mut Window, cx: &mut Context<Self>) {
        self.ui.update(cx, |ui, _| {
            ui.zoom = 100;
            ui.save();
        });
        cx.notify();
    }

    fn on_prompt_submit(&mut self, _: &PromptSubmit, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(request) = self
            .feedback
            .update(cx, |feedback, _| feedback.take_prompt())
        else {
            return;
        };
        let value = self.prompt_input.read(cx).value().trim().to_string();
        match request.action {
            PromptAction::AddWorkspace => {
                let added = self
                    .workspaces
                    .update(cx, |workspaces, _| workspaces.add(&value));
                match added {
                    Some(name) => {
                        self.switch_workspace(name, cx);
                        return;
                    }
                    None => self.toast(
                        cx,
                        format!("Workspace \"{value}\" already exists"),
                        Some(ToastKind::Warning),
                    ),
                }
            }
            PromptAction::RenameWorkspace(old) => {
                let renamed = self
                    .workspaces
                    .update(cx, |workspaces, _| workspaces.rename(&old, &value));
                if renamed.is_none() {
                    self.toast(
                        cx,
                        format!("Cannot rename workspace to \"{value}\""),
                        Some(ToastKind::Warning),
                    );
                }
            }
            PromptAction::RenameTerminalTab { repo, terminal_id } => {
                self.terminals.update(cx, |store, cx| {
                    store.rename(cx, &repo, &terminal_id, &value);
                });
                // Enter/Esc in the rename box hand the keyboard back to the shell.
                self.terminals.update(cx, |store, cx| {
                    store.focus_view(&terminal_id, _window, cx);
                });
            }
            PromptAction::CreateBranch { repo, start } => {
                if value.is_empty() {
                    self.toast(cx, "Branch name is required".into(), Some(ToastKind::Warning));
                } else {
                    let ops = self.ops(cx);
                    let mode = self.ui.read(cx).local_changes_mode.clone();
                    let task_repo = repo.clone();
                    let task_name = value.clone();
                    let task_start = start.clone();
                    ops::run_git_op(
                        cx,
                        &ops,
                        repo,
                        format!("Branch {value} created"),
                        ToastKind::Success,
                        false,
                        async move {
                            cano_core::git::branches::create_branch_with_options(
                                &task_repo,
                                &task_name,
                                true,
                                &mode,
                                task_start.as_deref(),
                            )
                            .await
                            .map(|r| r.stash_kept)
                        },
                    );
                }
            }
            PromptAction::CreateTag { repo, hash } => {
                if value.is_empty() {
                    self.toast(cx, "Tag name is required".into(), Some(ToastKind::Warning));
                } else {
                    let ops = self.ops(cx);
                    let task_repo = repo.clone();
                    let task_name = value.clone();
                    ops::run_git_op(
                        cx,
                        &ops,
                        repo,
                        format!("Tag {value} created"),
                        ToastKind::Success,
                        false,
                        async move {
                            cano_core::git::branches::create_tag(&task_repo, &task_name, Some(&hash), None)
                                .await
                                .map(|_| false)
                        },
                    );
                }
            }
            PromptAction::CreateStash { repo } => {
                let ops = self.ops(cx);
                let task_repo = repo.clone();
                let message = if value.is_empty() { "WIP".to_string() } else { value.clone() };
                ops::run_git_op(
                    cx,
                    &ops,
                    repo,
                    "Stash created".into(),
                    ToastKind::Stash,
                    false,
                    async move {
                        cano_core::git::branches::create_stash(&task_repo, &message)
                            .await
                            .map(|_| false)
                    },
                );
            }
        }
        cx.notify();
    }

    /// Per-tab Settings reset (footer button behind confirm): restores that
    /// tab's fields to the Vue store defaults and persists.
    fn reset_settings_tab(&self, cx: &mut Context<Self>, tab: SettingsTabKind) {
        match tab {
            SettingsTabKind::General => {
                self.ui.update(cx, |ui, _| {
                    ui.refresh_interval = 5;
                    ui.update_check_hours = 2;
                    ui.toast_duration_sec = 10;
                    ui.save();
                });
                cano_core::settings::write(&self.data_dir, |s| {
                    s.worktree_watcher = Some(true);
                    s.status_accelerators = Some(false);
                });
                self.core.set_worktree_watcher(true);
                self.repos.read(cx).set_worktree_watcher(true);
                self.core.set_status_accelerators(false);
            }
            SettingsTabKind::Appearance => {
                self.ui.update(cx, |ui, _| {
                    ui.font_size = 14;
                    ui.ui_font_family = String::new();
                    ui.save();
                });
            }
            SettingsTabKind::Remotes | SettingsTabKind::Ai => {
                // No persisted UI fields of their own in this tab's reset scope.
            }
            SettingsTabKind::Terminal => {
                self.ui.update(cx, |ui, _| {
                    ui.terminal_font_size = 14;
                    ui.terminal_font_family = crate::state::ui::default_terminal_font_family();
                    ui.terminal_shell = "pwsh".into();
                    ui.terminal_max_tabs = 6;
                    ui.terminal_full_width = false;
                    ui.terminal_background = "theme".into();
                    ui.terminal_background_color = "#1c1c26".into();
                    ui.save();
                });
            }
            SettingsTabKind::Shortcuts => {
                self.ui.update(cx, |ui, _| {
                    ui.shortcut_overrides.clear();
                    ui.save();
                });
                crate::views::actions::rebind_all_keys(cx, &Default::default());
            }
        }
        cx.notify();
    }

    fn ops(&self, _cx: &Context<Self>) -> OpDeps {
        OpDeps {
            feedback: self.feedback.clone(),
            repos: self.repos.clone(),
            graph: self.graph.clone(),
        }
    }

    /// Opens the stash prompt for the active repo (tab-bar stash button / dirty-worktree confirm).
    fn open_stash_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(repo) = self.repos.read(cx).active_path() else { return };
        self.ask_prompt(
            PromptRequest {
                label: "Stash changes".into(),
                initial: String::new(),
                placeholder: "Stash message".into(),
                confirm_label: "Stash".into(),
                action: PromptAction::CreateStash { repo },
            },
            window,
            cx,
        );
    }

    // ---- sync actions (Fetch/Pull/Push shortcuts + tab-bar pill) ----

    fn sync_fetch(&mut self, cx: &mut Context<Self>) {
        self.run_sync(cx, SyncKind::Fetch);
    }

    fn sync_pull(&mut self, cx: &mut Context<Self>) {
        self.run_sync(cx, SyncKind::Pull);
    }

    fn sync_push(&mut self, cx: &mut Context<Self>) {
        self.run_sync(cx, SyncKind::Push);
    }

    fn run_sync(&mut self, cx: &mut Context<Self>, kind: SyncKind) {
        if self.busy(cx) {
            return;
        }
        let Some(repo) = self.repos.read(cx).active_path() else { return };
        let ops = self.ops(cx);
        let auth = cano_core::auth::auth_git_env(&self.data_dir);
        let task_repo = repo.clone();
        let (done, toast_kind, fut): (String, ToastKind, std::pin::Pin<Box<dyn std::future::Future<Output = Result<bool, String>> + Send>>) =
            match kind {
                SyncKind::Fetch => (
                    "Fetched".into(),
                    ToastKind::Fetch,
                    Box::pin(async move {
                        cano_core::git::remotes::fetch_all(&task_repo, &auth).await.map(|_| false)
                    }),
                ),
                SyncKind::Pull => (
                    "Pulled".into(),
                    ToastKind::Pull,
                    Box::pin(async move {
                        cano_core::git::remotes::pull(&task_repo, false, &auth).await.map(|_| false)
                    }),
                ),
                SyncKind::Push => (
                    "Pushed".into(),
                    ToastKind::Push,
                    Box::pin(async move {
                        cano_core::git::remotes::push(&task_repo, false, &auth).await.map(|_| false)
                    }),
                ),
            };
        ops::run_git_op(cx, &ops, repo, done, toast_kind, false, fut);
    }

    /// Confirmed merge: like `run_git_op`, but a conflicted merge ends in a warning toast
    /// (not the error dialog) with the repo left on the target branch for Continue/Abort.
    fn run_merge(
        &self,
        cx: &mut Context<Self>,
        repo: String,
        source: String,
        target: String,
    ) {
        if self.busy(cx) {
            return;
        }
        self.feedback.update(cx, |feedback, _| feedback.busy = true);
        let core = self.core.clone();
        let task_repo = repo.clone();
        let task_source = source.clone();
        let task_target = target.clone();
        let rx = runtime::core_task(async move {
            match cano_core::git::merge::merge_into(&task_repo, &task_source, &task_target, "default", &core.undo).await {
                Ok(_) => Ok::<_, String>(false),
                Err(e) => {
                    if cano_core::git::refs::repo_state(&task_repo).merging {
                        Ok(true)
                    } else {
                        Err(e)
                    }
                }
            }
        });
        let done = format!("Merged {source} into {target}");
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                view.feedback.update(cx, |feedback, cx| {
                    feedback.busy = false;
                    match &result {
                        Ok(Ok(false)) => {
                            feedback.notify(done.clone(), Some(ToastKind::Success));
                        }
                        Ok(Ok(true)) => {
                            feedback.notify(
                                "Merge stopped with conflicts — resolve them, then Continue",
                                Some(ToastKind::Warning),
                            );
                        }
                        Ok(Err(e)) => feedback.notify_error(e.clone()),
                        Err(_) => {}
                    }
                    cx.notify();
                });
                let dir = repo.clone();
                let rx2 = runtime::core_task(async move {
                    cano_core::git::status::status_for(&dir).await
                });
                cx.spawn(async move |this, cx| {
                    if let Ok(Ok(status)) = rx2.await {
                        let _ = this.update(cx, |view, cx| {
                            let is_active = view.repos.read(cx).active_path().as_deref() == Some(repo.as_str());
                            view.repos.update(cx, |repos, _| repos.apply_status(status));
                            if is_active {
                                let graph = view.graph.clone();
                                graph.update(cx, |graph, cx| graph.refresh_log(cx));
                            }
                            cx.notify();
                        });
                    }
                })
                .detach();
                cx.notify();
            });
        })
        .detach();
    }

    /// Confirmed cherry-pick: a conflicted pick warns (the repo keeps CHERRY_PICK_HEAD for Continue).
    fn run_cherry_pick(
        &self,
        cx: &mut Context<Self>,
        repo: String,
        hash: String,
        short: String,
    ) {
        if self.busy(cx) {
            return;
        }
        self.feedback.update(cx, |feedback, _| feedback.busy = true);
        let core = self.core.clone();
        let task_repo = repo.clone();
        let task_hash = hash.clone();
        let rx = runtime::core_task(async move {
            match cano_core::git::merge::cherry_pick(&task_repo, &task_hash, &core.undo).await {
                Ok(()) => Ok::<_, String>(false),
                Err(e) => {
                    if cano_core::git::refs::repo_state(&task_repo).cherry_picking {
                        Ok(true)
                    } else {
                        Err(e)
                    }
                }
            }
        });
        let done = format!("Cherry-picked {short}");
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                view.feedback.update(cx, |feedback, cx| {
                    feedback.busy = false;
                    match &result {
                        Ok(Ok(false)) => {
                            feedback.notify(done.clone(), Some(ToastKind::Success));
                        }
                        Ok(Ok(true)) => {
                            feedback.notify(
                                "Cherry-pick stopped due to conflicts — resolve them, then Continue",
                                Some(ToastKind::Warning),
                            );
                        }
                        Ok(Err(e)) => feedback.notify_error(e.clone()),
                        Err(_) => {}
                    }
                    cx.notify();
                });
                let dir = repo.clone();
                let rx2 = runtime::core_task(async move {
                    cano_core::git::status::status_for(&dir).await
                });
                cx.spawn(async move |this, cx| {
                    if let Ok(Ok(status)) = rx2.await {
                        let _ = this.update(cx, |view, cx| {
                            let is_active = view.repos.read(cx).active_path().as_deref() == Some(repo.as_str());
                            view.repos.update(cx, |repos, _| repos.apply_status(status));
                            if is_active {
                                let graph = view.graph.clone();
                                graph.update(cx, |graph, cx| graph.refresh_log(cx));
                            }
                            cx.notify();
                        });
                    }
                })
                .detach();
                cx.notify();
            });
        })
        .detach();
    }

    fn on_prompt_cancel(&mut self, _: &PromptCancel, _window: &mut Window, cx: &mut Context<Self>) {
        self.feedback.update(cx, |feedback, _| {
            feedback.take_prompt();
        });
        cx.notify();
    }

    fn on_confirm_yes(&mut self, _: &ConfirmYes, window: &mut Window, cx: &mut Context<Self>) {
        let Some(request) = self
            .feedback
            .update(cx, |feedback, _| feedback.take_confirm())
        else {
            return;
        };
        match request.action {
            ConfirmAction::CloseRepoTab(path) => {
                self.repos.update(cx, |repos, _| repos.close_path(&path));
                self.persist_session(cx);
            }
            ConfirmAction::KillRepoTerminals(repo) => {
                self.terminals.update(cx, |store, cx| store.kill_repo(cx, &repo));
            }
            ConfirmAction::KillAllTerminals => {
                self.terminals.update(cx, |store, cx| store.kill_all(cx));
            }
            ConfirmAction::KillTerminalTab { repo, terminal_id } => {
                self.terminals.update(cx, |store, cx| {
                    store.kill_tab(cx, &repo, &terminal_id);
                    store.focus_active(&repo, window, cx);
                });
            }
            ConfirmAction::DiscardFiles {
                repo,
                entries,
                done_message,
            } => {
                let entries: Vec<cano_core::git::changes::DiscardEntry> = entries
                    .into_iter()
                    .map(|(path, untracked)| cano_core::git::changes::DiscardEntry { path, untracked })
                    .collect();
                self.run_discard(cx, repo, entries, done_message);
            }
            ConfirmAction::DiscardAllUnstaged(repo) => {
                self.run_discard_all_unstaged(cx, repo);
            }
            ConfirmAction::DeleteBranch { repo, name } => {
                let ops = self.ops(cx);
                let task_repo = repo.clone();
                let task_name = name.clone();
                ops::run_git_op(cx, &ops, repo, format!("Branch {name} deleted"), ToastKind::Success, false, async move {
                    cano_core::git::branches::delete_branch(&task_repo, &task_name).await.map(|_| false)
                });
            }
            ConfirmAction::DeleteRemoteBranch { repo, reference } => {
                let ops = self.ops(cx);
                let auth = cano_core::auth::auth_git_env(&self.data_dir);
                let task_repo = repo.clone();
                let task_ref = reference.clone();
                ops::run_git_op(cx, &ops, repo, "Remote branch deleted".into(), ToastKind::Success, false, async move {
                    cano_core::git::remotes::delete_remote_branch(&task_repo, &task_ref, &auth).await.map(|_| false)
                });
            }
            ConfirmAction::DeleteTag { repo, name } => {
                let ops = self.ops(cx);
                let task_repo = repo.clone();
                let task_name = name.clone();
                ops::run_git_op(cx, &ops, repo, format!("Tag {name} deleted"), ToastKind::Success, false, async move {
                    cano_core::git::branches::delete_tag(&task_repo, &task_name).await.map(|_| false)
                });
            }
            ConfirmAction::DeleteRemoteTag { repo, name } => {
                let ops = self.ops(cx);
                let auth = cano_core::auth::auth_git_env(&self.data_dir);
                let task_repo = repo.clone();
                let task_name = name.clone();
                ops::run_git_op(cx, &ops, repo, format!("Remote tag {name} deleted"), ToastKind::Success, false, async move {
                    cano_core::git::remotes::delete_remote_tag(&task_repo, &task_name, &auth).await.map(|_| false)
                });
                self.repos.update(cx, |repos, cx| {
                    let auth2 = cano_core::auth::auth_git_env(&self.data_dir.clone());
                    repos.ensure_remote_tags(cx, auth2, true);
                });
            }
            ConfirmAction::DropStash { repo, index } => {
                let ops = self.ops(cx);
                let core = self.core.clone();
                let task_repo = repo.clone();
                ops::run_git_op(cx, &ops, repo, "Stash dropped".into(), ToastKind::Stash, true, async move {
                    cano_core::git::branches::drop_stash(&task_repo, index, &core.undo).await.map(|_| false)
                });
            }
            ConfirmAction::ForcePush { repo, branch } => {
                let ops = self.ops(cx);
                let auth = cano_core::auth::auth_git_env(&self.data_dir);
                let task_repo = repo.clone();
                ops::run_git_op(cx, &ops, repo, "Force-pushed".into(), ToastKind::Push, false, async move {
                    match &branch {
                        Some(name) => cano_core::git::remotes::push_branch(&task_repo, name, true, &auth).await.map(|_| false),
                        None => cano_core::git::remotes::push(&task_repo, true, &auth).await.map(|_| false),
                    }
                });
            }
            ConfirmAction::CheckoutConfirmed {
                repo,
                reference,
                remote,
                local_changes,
                target,
            } => {
                let ops = self.ops(cx);
                let task_repo = repo.clone();
                let task_ref = reference.clone();
                let mode = local_changes.clone();
                ops::run_git_op(
                    cx,
                    &ops,
                    repo,
                    format!("Checked out {target}"),
                    ToastKind::Success,
                    false,
                    async move {
                        if remote {
                            cano_core::git::branches::checkout_remote_with_options(&task_repo, &task_ref, &mode)
                                .await
                                .map(|r| r.stash_kept)
                        } else {
                            cano_core::git::branches::checkout_with_options(&task_repo, &task_ref, &mode)
                                .await
                                .map(|r| r.stash_kept)
                        }
                    },
                );
            }
            ConfirmAction::MergeBranch { repo, source, target } => {
                self.run_merge(cx, repo, source, target);
            }
            ConfirmAction::CherryPickOnto {
                repo, hash, short, ..
            } => {
                self.run_cherry_pick(cx, repo, hash, short);
            }
            ConfirmAction::RevertCommit { repo, hash, short } => {
                let ops = self.ops(cx);
                let core = self.core.clone();
                let task_repo = repo.clone();
                let task_hash = hash.clone();
                ops::run_git_op(cx, &ops, repo, format!("Reverted {short}"), ToastKind::Success, true, async move {
                    cano_core::git::commits::revert_commit(&task_repo, &task_hash, &core.undo).await.map(|_| false)
                });
            }
            ConfirmAction::ResetTo {
                repo,
                hash,
                short,
                mode,
            } => {
                let ops = self.ops(cx);
                let core = self.core.clone();
                let undoable = mode != "hard";
                let task_repo = repo.clone();
                let task_hash = hash.clone();
                let task_mode = mode.clone();
                ops::run_git_op(cx, &ops, repo, format!("Reset to {short}"), ToastKind::Success, undoable, async move {
                    cano_core::git::merge::reset_to(&task_repo, &task_hash, &task_mode, &core.undo).await.map(|_| false)
                });
            }
            ConfirmAction::OpenStashPrompt { .. } => {
                self.open_stash_prompt(window, cx);
            }
            ConfirmAction::ResetSettingsTab(tab) => {
                self.reset_settings_tab(cx, tab);
            }
            ConfirmAction::DeleteWorkspace(name) => {
                // Deleting the active workspace first switches to another one, as the Vue button does.
                let fallback = {
                    let workspaces = self.workspaces.read(cx);
                    if workspaces.active == name {
                        workspaces.names.iter().find(|candidate| **candidate != name).cloned()
                    } else {
                        None
                    }
                };
                if let Some(fallback) = fallback {
                    self.switch_workspace(fallback, cx);
                }
                if self.workspaces.update(cx, |workspaces, _| workspaces.remove(&name)) {
                    self.toast(cx, format!("Workspace {name} deleted"), Some(ToastKind::Success));
                }
            }
        }
        cx.notify();
    }

    fn on_confirm_no(&mut self, _: &ConfirmNo, _window: &mut Window, cx: &mut Context<Self>) {
        self.feedback.update(cx, |feedback, _| {
            feedback.take_confirm();
        });
        cx.notify();
    }

    /// Runs a confirmed discard (Phase 3) on the core and refreshes that repo's status afterwards.
    fn run_discard(
        &self,
        cx: &mut Context<Self>,
        repo: String,
        entries: Vec<cano_core::git::changes::DiscardEntry>,
        done_message: String,
    ) {
        self.feedback.update(cx, |feedback, _| feedback.busy = true);
        let dir = repo.clone();
        let rx = runtime::core_task(async move {
            cano_core::git::changes::discard(&dir, &entries).await?;
            cano_core::git::status::status_for(&dir).await
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                view.feedback.update(cx, |feedback, cx| {
                    feedback.busy = false;
                    match &result {
                        Ok(Ok(_)) => {
                            feedback.notify(done_message.clone(), Some(ToastKind::Success));
                        }
                        Ok(Err(e)) => feedback.notify_error(e.clone()),
                        Err(_) => {}
                    }
                    cx.notify();
                });
                if let Ok(Ok(status)) = &result {
                    view.repos.update(cx, |repos, _| repos.apply_status(status.clone()));
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn run_discard_all_unstaged(&self, cx: &mut Context<Self>, repo: String) {
        self.feedback.update(cx, |feedback, _| feedback.busy = true);
        let dir = repo.clone();
        let rx = runtime::core_task(async move {
            cano_core::git::changes::discard_unstaged(&dir).await?;
            cano_core::git::status::status_for(&dir).await
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                view.feedback.update(cx, |feedback, cx| {
                    feedback.busy = false;
                    match &result {
                        Ok(Ok(_)) => {
                            feedback.notify("Unstaged changes discarded", Some(ToastKind::Success));
                        }
                        Ok(Err(e)) => feedback.notify_error(e.clone()),
                        Err(_) => {}
                    }
                    cx.notify();
                });
                if let Ok(Ok(status)) = &result {
                    view.repos.update(cx, |repos, _| repos.apply_status(status.clone()));
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Executes a pinned toast Undo (Phase 3 journal) against its pinned repo, then refreshes that
    /// repo's status and (when it is still the active one) its log.
    fn run_undo(&self, cx: &mut Context<Self>, repo: String, journal_id: u64) {
        let core = self.repos.read(cx).core.clone();
        self.feedback.update(cx, |feedback, _| feedback.busy = true);
        let dir = repo.clone();
        let rx = runtime::core_task(async move {
            let done = core.undo.undo(&dir, journal_id).await?;
            let status = cano_core::git::status::status_for(&dir).await?;
            Ok::<_, String>((done, status))
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                view.feedback.update(cx, |feedback, cx| {
                    feedback.busy = false;
                    match &result {
                        Ok(Ok((done, _))) => {
                            feedback.notify(done.clone(), Some(ToastKind::Success));
                        }
                        Ok(Err(e)) => feedback.notify_error(e.clone()),
                        Err(_) => {}
                    }
                    cx.notify();
                });
                if let Ok(Ok((_, status))) = &result {
                    let is_active = view.repos.read(cx).active_path().as_deref() == Some(repo.as_str());
                    view.repos.update(cx, |repos, _| repos.apply_status(status.clone()));
                    if is_active {
                        let graph = view.graph.clone();
                        graph.update(cx, |graph, cx| graph.refresh_log(cx));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn on_noop_phase(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        // Split-pane focus moves (Phase 6 splits are deferred): bindings are
        // registered so the keys never fall through to a text input by accident.
        let _ = cx;
    }

    // ---- terminal actions (Phase 6) ----

    fn on_toggle_terminal(&mut self, _: &ToggleTerminal, window: &mut Window, cx: &mut Context<Self>) {
        let Some(repo) = self.repos.read(cx).active_path() else { return };
        self.terminals.update(cx, |store, cx| store.toggle(cx, window, &repo));
        cx.notify();
    }

    fn on_terminal_new_tab(&mut self, _: &TerminalNewTab, window: &mut Window, cx: &mut Context<Self>) {
        // Only while the keyboard is inside a terminal panel (Vue capture rule).
        let Some((repo, _)) = self.terminals.read(cx).terminal_focused(window, cx) else {
            return;
        };
        self.terminals.update(cx, |store, cx| {
            store.create_tab(cx, window, &repo);
        });
        cx.notify();
    }

    fn on_terminal_tab_cycle(&mut self, window: &mut Window, cx: &mut Context<Self>, delta: i32) {
        let Some((repo, _)) = self.terminals.read(cx).terminal_focused(window, cx) else {
            return;
        };
        self.terminals.update(cx, |store, cx| store.cycle(cx, window, &repo, delta));
        cx.notify();
    }

    fn on_terminal_rename(&mut self, _: &TerminalRenameTab, window: &mut Window, cx: &mut Context<Self>) {
        let Some((repo, terminal_id)) = self.terminals.read(cx).terminal_focused(window, cx) else {
            return;
        };
        let tab = self
            .terminals
            .read(cx)
            .peek(&repo)
            .and_then(|s| s.tabs.iter().find(|t| t.id == terminal_id).cloned());
        if let Some(tab) = tab {
            let label = self.terminals.read(cx).tab_label(&tab, cx);
            self.ask_prompt(
                PromptRequest {
                    label: "Rename terminal tab".into(),
                    initial: if tab.rename.is_some() { label } else { String::new() },
                    placeholder: String::new(),
                    confirm_label: "Rename".into(),
                    action: PromptAction::RenameTerminalTab {
                        repo,
                        terminal_id,
                    },
                },
                window,
                cx,
            );
        }
    }

    fn on_terminal_close_panel(&mut self, _: &TerminalClosePanel, window: &mut Window, cx: &mut Context<Self>) {
        // Alt+F4 while the panel has focus: the header ✕'s confirm (kill repo shells).
        let Some((repo, _)) = self.terminals.read(cx).terminal_focused(window, cx) else {
            return;
        };
        self.feedback.update(cx, |feedback, cx| {
            feedback.ask_confirm(
                "Close all terminals in this repository? Their shells will be ended.",
                "Close all",
                ConfirmAction::KillRepoTerminals(repo),
            );
            cx.notify();
        });
        cx.notify();
    }

    /// `Alt+Enter` toggles the terminal's full height while a shell has focus;
    /// outside the panel it toggles the topmost overlay's fullscreen
    /// (preview over blame over history over conflict over diff).
    fn toggle_top_fullscreen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((repo, _)) = self.terminals.read(cx).terminal_focused(window, cx) {
            self.terminals.update(cx, |store, cx| store.toggle_expanded(cx, window, &repo));
            cx.notify();
            return;
        }
        if self.preview.read(cx).is_open() {
            self.preview.update(cx, |view, cx| view.toggle_fullscreen(cx));
        } else if self.blame.read(cx).is_open() {
            self.blame.update(cx, |view, cx| view.toggle_fullscreen(cx));
        } else if self.history.read(cx).is_open() {
            self.history.update(cx, |view, cx| view.toggle_fullscreen(cx));
        } else if self.conflict.read(cx).is_open() {
            self.conflict.update(cx, |view, cx| view.toggle_fullscreen(cx));
        } else if self.diff.read(cx).is_open() {
            self.diff.update(cx, |view, cx| view.toggle_fullscreen(cx));
        }
        cx.notify();
    }

    // ---- clone modal ----

    fn pick_clone_dest(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose destination folder".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                if let Some(path) = paths.first() {
                    let dest = path.clone();
                    let _ = this.update(cx, |view, cx| {
                        view.clone_dest = Some(dest);
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    fn do_clone(&mut self, cx: &mut Context<Self>) {
        if self.clone_busy {
            return;
        }
        let url = self.clone_url.read(cx).value().trim().to_string();
        if url.is_empty() {
            self.error(cx, "Repository URL is required".into());
            return;
        }
        let Some(parent) = self.clone_dest.clone() else {
            self.error(cx, "Choose a destination folder first".into());
            return;
        };
        let folder =
            cano_core::clone_name::sanitize(&cano_core::clone_name::extract_repo_folder_name(&url));
        let folder_error = cano_core::clone_name::folder_error(&folder);
        if !folder_error.is_empty() {
            self.error(cx, folder_error);
            return;
        }
        let dest = parent.join(&folder);
        let dest_str = dest.to_string_lossy().into_owned();
        self.clone_busy = true;
        cx.notify();
        let core = self.core.clone();
        let data_dir = self.data_dir.clone();
        let rx = runtime::core_task(async move {
            let auth = cano_core::auth::auth_git_env(&data_dir);
            cano_core::git::remotes::clone(&url, &dest, &auth).await?;
            RepoStore::open_on_core(core, dest_str).await
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                view.clone_busy = false;
                match result {
                    Ok(Ok(status)) => {
                        view.clone_open = false;
                        view.repos.update(cx, |repos, _| repos.apply_opened(status));
                        view.persist_session(cx);
                    }
                    Ok(Err(e)) => view
                        .feedback
                        .update(cx, |feedback, _| feedback.notify_error(e)),
                    Err(_) => {
                        // Sender dropped (view gone); nothing to report.
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

// ---- rendering ----

fn on_accent(_theme: &Theme) -> Hsla {
    theme::hsla(crate::theme::tokens::scale::ON_ACCENT)
}

/// The tab colour palette (`REPO_TAB_COLOR_OPTIONS` in the Vue ui store), stored as #rrggbb.
const REPO_TAB_COLOR_OPTIONS: [(&str, &str); 16] = [
    ("Green", "#32d74b"),
    ("Pink", "#ff2d92"),
    ("Blue", "#0a84ff"),
    ("Orange", "#ff9f0a"),
    ("Purple", "#bf5af2"),
    ("Teal", "#00c7be"),
    ("Yellow", "#ffd60a"),
    ("Red", "#ff3b30"),
    ("Lime", "#a3e635"),
    ("Rose", "#ff8fab"),
    ("Sky", "#5ac8fa"),
    ("Coral", "#ff7a45"),
    ("Indigo", "#5e5ce6"),
    ("Lavender", "#c3a6ff"),
    ("Brown", "#ac8e68"),
    ("Gray", "#8e8e93"),
];

fn tab_color(theme: &Theme, hex: &str) -> Hsla {
    // Repo tab colours are stored as #rrggbb (REPO_TAB_COLOR_OPTIONS); anything else falls back to teal.
    let bytes = hex.strip_prefix('#').unwrap_or("");
    if bytes.len() == 6 {
        if let Ok(v) = u32::from_str_radix(bytes, 16) {
            return theme::hsla((v << 8) | 0xff);
        }
    }
    theme.teal
}

fn kbd(theme: &Theme, label: &str) -> impl IntoElement {
    div()
        .flex_none()
        .px(px(7.0))
        .py(px(1.0))
        .rounded(px(theme.radius_pill))
        .bg(theme.surface_3)
        .border_1()
        .border_color(theme.line_soft)
        .font(theme.mono_font())
        .text_size(px(10.0))
        .text_color(theme.text_secondary)
        .child(label.to_string())
}

#[derive(Clone, Copy, PartialEq)]
enum SyncKind {
    Fetch,
    Pull,
    Push,
}

#[derive(Clone, Copy, PartialEq)]
enum BtnKind {
    Primary,
    Ghost,
    Danger,
}

fn button(theme: &Theme, id: &str, label: &str, kind: BtnKind) -> gpui::Stateful<Div> {
    let (bg, fg, border) = match kind {
        BtnKind::Primary => (theme.teal_dark, on_accent(theme), theme.teal_dark),
        BtnKind::Ghost => (theme.surface_2, theme.text_secondary, theme.line),
        BtnKind::Danger => (theme.red, on_accent(theme), theme.red),
    };
    div()
        .id(SharedString::from(id.to_string()))
        .h(px(28.0))
        .px(px(12.0))
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_color(fg)
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |style| match kind {
            BtnKind::Primary => style.bg(theme.teal).border_color(theme.teal),
            BtnKind::Ghost => style
                .bg(theme.surface_3)
                .border_color(theme.text_muted)
                .text_color(theme.text),
            BtnKind::Danger => style.bg(theme::tint(theme.red, 0.85)),
        })
        .child(label.to_string())
}

fn modal_overlay(theme: &Theme, content: impl IntoElement) -> Div {
    div()
        .absolute()
        .occlude()
        .left_0()
        .top_0()
        .right_0()
        .bottom_0()
        .bg(theme::with_alpha(theme.canvas, 0.5))
        .flex()
        .items_center()
        .justify_center()
        .child(content)
}

fn modal_card(theme: &Theme, title: &str, width: f32) -> Div {
    div()
        .w(px(width))
        .max_w(px(1280.0))
        .overflow_hidden()
        .bg(theme.surface_1)
        .border_1()
        .border_color(theme.line)
        .rounded(px(theme.radius_card))
        .shadow(vec![
            gpui::BoxShadow::new(px(0.0), px(24.0), theme.shadow).blur_radius(px(80.0)),
        ])
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(9.0))
                .px(px(15.0))
                .py(px(12.0))
                .border_b_1()
                .border_color(theme.line_soft)
                .text_size(px(13.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text)
                .child(title.to_string()),
        )
}

fn modal_body() -> gpui::Stateful<Div> {
    div()
        .id("modal-body")
        .px(px(16.0))
        .py(px(14.0))
        .flex()
        .flex_col()
        .gap(px(12.0))
        .max_h(px(420.0))
        .overflow_y_scroll()
}

fn modal_actions(theme: &Theme) -> Div {
    div()
        .flex()
        .justify_end()
        .gap(px(8.0))
        .px(px(15.0))
        .py(px(10.0))
        .border_t_1()
        .border_color(theme.line_soft)
}

impl RootView {
    fn scale(&self, cx: &Context<Self>) -> f32 {
        let ui = self.ui.read(cx);
        (ui.font_size as f32 / 14.0) * (ui.zoom as f32 / 100.0)
    }

    fn tab_bar(&self, cx: &mut Context<Self>, theme: &Theme, scale: f32, window_width: f32) -> impl IntoElement {
        let workspaces = self.workspaces.read(cx);
        let active_ws = workspaces.active.clone();
        let ui = self.ui.read(cx).clone();
        let tabs: Vec<crate::state::repo::RepoTab> = self.repos.read(cx).tabs.clone();
        let active_idx = self.repos.read(cx).active;
        let widths = compute_panel_widths(window_width, ui.sidebar_width, ui.right_panel_width);
        let sidebar_w = if ui.sidebar_mini { 64.0 } else { widths.sidebar };
        let right_w = widths.right;

        let initial = active_ws
            .chars()
            .next()
            .unwrap_or('M')
            .to_ascii_uppercase()
            .to_string();
        let workspace_btn = div()
            .id("workspace-btn")
            .flex_1()
            .min_w_0()
            .h(px(28.0))
            .pl(px(1.0))
            .pr(px(10.0))
            .rounded_full()
            .flex()
            .items_center()
            .gap(px(8.0))
            .cursor_pointer()
            .hover(move |style| style.bg(theme.surface_hover))
            .on_click(cx.listener(|view, _ev: &ClickEvent, _w, cx| {
                view.workspace_menu_open = !view.workspace_menu_open;
                view.open_menu_open = false;
                cx.notify();
            }))
            .child(
                div()
                    .flex_none()
                    .size(px(28.0))
                    .rounded_full()
                    .bg(theme::tint(theme.teal, 0.18))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(theme.teal)
                    .text_size(px(13.0 * scale))
                    .font_weight(gpui::FontWeight::BOLD)
                    .child(initial),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .truncate()
                    .text_size(px(13.0 * scale))
                    .text_color(theme.text)
                    .child(active_ws.clone()),
            )
            .child(icon("lucide/chevron-down", 14.0, theme.text_muted));
        let workspace_capsule = div()
            .flex_none()
            .w(px(sidebar_w))
            .h(px(34.0))
            .rounded_full()
            .bg(theme.surface_2)
            .border_1()
            .border_color(theme.line_soft)
            .flex()
            .items_center()
            .gap(px(2.0))
            .pl(px(2.0))
            .pr(px(4.0))
            .child(workspace_btn);

        let mut tab_row = div()
            .id("repo-tab-scroll")
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(6.0))
            .overflow_x_scroll()
            .pr(px(16.0));
        for (idx, tab) in tabs.iter().enumerate() {
            let is_active = Some(idx) == active_idx;
            let close_path = tab.path.clone();
            let tab_color_hex = ui.repo_tab_colors.get(&tab.path).cloned();
            let (menu_path, menu_name) = (tab.path.clone(), tab.name.clone());
            let tone = tab_color_hex
                .as_ref()
                .map(|hex| tab_color(theme, hex))
                .unwrap_or(theme.teal);
            let mut tab_div = div()
                .id(SharedString::from(format!("repo-tab-{idx}")))
                .flex_none()
                .max_w(px(240.0))
                .min_w_0()
                .h(px(32.0))
                .pl(px(12.0))
                .pr(px(6.5))
                .rounded_full()
                .border(px(1.5))
                .border_color(if is_active {
                    tone
                } else {
                    theme::with_alpha(tone, 0.0)
                })
                .flex()
                .items_center()
                .gap(px(6.0))
                .cursor_pointer()
                .bg(if is_active {
                    theme::tint(tone, 0.06)
                } else {
                    theme::with_alpha(theme.surface_hover, 0.0)
                })
                .hover(move |style| {
                    if is_active {
                        style
                    } else {
                        style.bg(theme::with_alpha(theme.surface_hover, 0.6))
                    }
                })
                .text_size(px(13.0 * scale))
                .text_color(if is_active {
                    theme.text
                } else {
                    theme.text_muted
                })
                .on_click(cx.listener(move |view, _ev: &ClickEvent, _w, cx| {
                    view.open_menu_open = false;
                    view.workspace_menu_open = false;
                    view.repos.update(cx, |repos, _| repos.select_tab(idx));
                    view.persist_session(cx);
                    view.ensure_graph_log(cx);
                    cx.notify();
                }));
            tab_div = tab_div.on_mouse_down(
                gpui::MouseButton::Right,
                cx.listener(move |view, ev: &gpui::MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    let (x, y) = (ev.position.x.as_f32(), ev.position.y.as_f32());
                    view.open_tab_menu(window, cx, menu_path.clone(), menu_name.clone(), x, y);
                }),
            );
            if let Some(hex) = &tab_color_hex {
                let c = tab_color(theme, hex);
                tab_div = tab_div.child(
                    div()
                        .flex_none()
                        .size(px(12.0))
                        .rounded_full()
                        .bg(theme::tint(theme.text, 0.18))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(div().size(px(8.0)).rounded_full().bg(c)),
                );
            }
            tab_div = tab_div
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .truncate()
                        .child(tab.name.clone()),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("repo-tab-close-{idx}")))
                        .flex_none()
                        .size(px(20.0))
                        .rounded_full()
                        .bg(theme::tint(theme.text, 0.08))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |style| style.bg(theme::tint(theme.red, 0.18)))
                        .on_click(cx.listener(move |view, _ev: &ClickEvent, _w, cx| {
                            cx.stop_propagation();
                            let name = view
                                .repos
                                .read(cx)
                                .tabs
                                .iter()
                                .find(|t| t.path == close_path)
                                .map(|t| t.name.clone())
                                .unwrap_or_default();
                            view.feedback.update(cx, |feedback, _| {
                                feedback.ask_confirm(
                                    format!("Close repository \"{name}\"?"),
                                    "Close",
                                    ConfirmAction::CloseRepoTab(close_path.clone()),
                                )
                            });
                            cx.notify();
                        }))
                        .child(icon("lucide/x", 12.0, theme.text)),
                );
            tab_row = tab_row.child(tab_div);
        }

        let open_btn = div()
            .id("open-repo-btn")
            .flex_none()
            .size(px(28.0))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |style| style.bg(theme::tint(theme.green, 0.14)))
            .on_click(cx.listener(|view, _ev: &ClickEvent, _w, cx| {
                view.open_menu_open = !view.open_menu_open;
                view.workspace_menu_open = false;
                cx.notify();
            }))
            .child(icon("lucide/plus", 15.0, theme.green));

        // Sync pill (TabBar .tab-sync-actions): Push/Pull segments with ahead/behind counts,
        // plus round Fetch and Stash buttons.
        let (ahead, behind, has_repo) = {
            let repos = self.repos.read(cx);
            let status = repos.active_tab().and_then(|t| t.status.clone());
            (
                status.as_ref().map(|s| s.ahead).unwrap_or(0),
                status.as_ref().map(|s| s.behind).unwrap_or(0),
                repos.active_path().is_some(),
            )
        };
        let sync_segment = |cx: &mut Context<Self>,
                            id: &'static str,
                            icon_name: &'static str,
                            label: &'static str,
                            count: u32,
                            color: Hsla,
                            push: bool| {
            let label_color = if count > 0 { color } else { theme.text_secondary };
            let mut seg = div()
                .id(SharedString::from(id.to_string()))
                .flex_1()
                .min_w_0()
                .h_full()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .pl(px(4.0))
                .pr(px(6.0))
                .cursor_pointer()
                .hover(move |style| style.bg(theme::tint(color, 0.14)))
                .child(
                    div()
                        .flex_none()
                        .size(px(22.0))
                        .rounded_full()
                        .bg(theme::tint(color, 0.18))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(icon_name, 13.0, color)),
                )
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .truncate()
                        .text_size(px(11.0 * scale))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(label_color)
                        .child(label.to_string()),
                );
            if count > 0 {
                seg = seg.child(
                    div()
                        .flex_none()
                        .text_size(px(11.0 * scale))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme::with_alpha(label_color, 0.85))
                        .child(count.to_string()),
                );
            }
            seg.on_click(cx.listener(move |view, _ev: &ClickEvent, _w, cx| {
                if push {
                    view.sync_push(cx);
                } else {
                    view.sync_pull(cx);
                }
            }))
        };
        let mut sync_pill = div()
            .id("tab-sync-actions")
            .flex_1()
            .min_w_0()
            .h(px(38.0))
            .p(px(4.0))
            .rounded_full()
            .bg(theme.surface_2)
            .border_1()
            .border_color(theme.line_soft)
            .flex()
            .items_center()
            .gap(px(2.0));
        if has_repo {
            sync_pill = sync_pill
                .child(sync_segment(cx, "sync-push", "lucide/arrow-up", "Push", ahead, theme.green, true))
                .child(div().flex_none().w(px(1.0)).h(px(16.0)).bg(theme.line_soft))
                .child(sync_segment(cx, "sync-pull", "lucide/arrow-down", "Pull", behind, theme.blue, false));
        }
        let tab_group = div()
            .flex_1()
            .min_w_0()
            .h(px(34.0))
            .flex()
            .items_center()
            .child(tab_row)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(2.0))
                    .pl(px(2.0))
                    .child(div().w(px(1.0)).h(px(14.0)).bg(theme.line_soft).mr(px(4.0)))
                    .child(open_btn)
                    .child(
                        div()
                            .id("open-in-btn")
                            .flex_none()
                            .size(px(28.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |style| style.bg(theme::tint(theme.teal, 0.14)))
                            .child(icon("lucide/square-arrow-out-up-right", 14.0, theme.teal)),
                    ),
            );
        let sync_actions = div()
            .flex_none()
            .w(px(right_w))
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(sync_pill)
            .child(
                div()
                    .id("sync-fetch")
                    .size(px(32.0))
                    .rounded_full()
                    .border_1()
                    .border_color(theme::tint(theme.orange, 0.30))
                    .bg(theme::tint(theme.orange, 0.14))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |style| {
                        style.bg(theme::tint(theme.orange, 0.22)).border_color(theme::tint(theme.orange, 0.45))
                    })
                    .on_click(cx.listener(|view, _ev: &ClickEvent, _w, cx| view.sync_fetch(cx)))
                    .child(icon("lucide/refresh-cw", 15.0, theme.orange)),
            )
            .child(
                div()
                    .id("sync-stash")
                    .size(px(32.0))
                    .rounded_full()
                    .border_1()
                    .border_color(theme::tint(theme.purple, 0.30))
                    .bg(theme::tint(theme.purple, 0.14))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |style| {
                        style.bg(theme::tint(theme.purple, 0.22)).border_color(theme::tint(theme.purple, 0.45))
                    })
                    .on_click(cx.listener(|view, _ev: &ClickEvent, window, cx| {
                        view.open_stash_prompt(window, cx)
                    }))
                    .child(icon("lucide/archive", 15.0, theme.purple)),
            );

        div()
            .id("tab-bar")
            .h(px(48.0))
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(0.0))
            .child(workspace_capsule)
            .child(div().flex_none().w(px(6.0)))
            .child(tab_group)
            .child(div().flex_none().w(px(6.0)))
            .child(sync_actions)
    }

    /// Repo tab right-click menu (RepoTabContextMenu.vue): tab colour swatches, clear, kill the repo's terminals.
    fn open_tab_menu(&mut self, window: &mut Window, cx: &mut Context<Self>, path: String, name: String, x: f32, y: f32) {
        let current = self.ui.read(cx).repo_tab_colors.get(&path).map(|hex| hex.to_lowercase());
        let terminal_count = self.terminals.read(cx).tab_count(&path);
        let ui = self.ui.clone();
        let pick_path = path.clone();
        let mut entries = vec![MenuEntry::Swatches {
            options: REPO_TAB_COLOR_OPTIONS.iter().map(|(label, hex)| (label.to_string(), hex.to_string())).collect(),
            current: current.clone(),
            action: Rc::new(move |hex, _window, cx| {
                ui.update(cx, |ui, cx| {
                    ui.repo_tab_colors.insert(pick_path.clone(), hex);
                    ui.save();
                    cx.notify();
                });
            }),
        }];
        entries.push(MenuEntry::Sep);
        let ui = self.ui.clone();
        let clear_path = path.clone();
        entries.push(MenuEntry::Item(
            MenuItem::new(
                "Clear color",
                "lucide/x",
                MenuTone::Neutral,
                Rc::new(move |_window, cx| {
                    ui.update(cx, |ui, cx| {
                        ui.repo_tab_colors.remove(&clear_path);
                        ui.save();
                        cx.notify();
                    });
                }),
            )
            .disabled(current.is_none()),
        ));
        if terminal_count > 0 {
            let feedback = self.feedback.clone();
            let kill_path = path.clone();
            let kill_name = name.clone();
            entries.push(MenuEntry::Item(
                MenuItem::new(
                    "Kill all terminals",
                    "lucide/terminal",
                    MenuTone::Red,
                    Rc::new(move |_window, cx| {
                        feedback.update(cx, |feedback, cx| {
                            feedback.ask_confirm(
                                format!("Kill every terminal of {kill_name}?"),
                                "Kill",
                                ConfirmAction::KillRepoTerminals(kill_path.clone()),
                            );
                            cx.notify();
                        });
                    }),
                )
                .hint(terminal_count.to_string())
                .danger(true),
            ));
        }
        let header = MenuHeader {
            title: name,
            subtitle: "Tab color".into(),
            icon: "lucide/palette",
            tone: MenuTone::Teal,
            mono: false,
        };
        self.menu.update(cx, |menu, cx| menu.open(window, cx, MenuState::new(x, y, Some(header), entries)));
    }

    fn workspace_menu(
        &self,
        cx: &mut Context<Self>,
        theme: &Theme,
        scale: f32,
    ) -> impl IntoElement {
        let workspaces = self.workspaces.read(cx);
        let names = workspaces.names.clone();
        let active = workspaces.active.clone();
        let can_delete = names.len() > 1;
        let entity = cx.entity();
        let mut column = div().flex().flex_col().gap(px(2.0));
        for (index, name) in names.iter().enumerate() {
            let is_active = *name == active;
            let target = name.clone();
            let rename_target = name.clone();
            let delete_target = name.clone();
            let drop_entity = entity.clone();
            let drop_hover = theme.surface_hover;
            let row_action = |id: String, icon_name: &'static str, color: Hsla| {
                div()
                    .id(SharedString::from(id))
                    .size(px(22.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme::tint(color, 0.15)))
                    .child(icon(icon_name, 12.0, color))
            };
            let mut actions = div()
                .flex()
                .items_center()
                .gap(px(2.0))
                .invisible()
                .group_hover(WORKSPACE_ROW_GROUP, |style| style.visible())
                .child(
                    row_action(format!("ws-rename-{name}"), "lucide/pencil", theme.text_secondary).on_click(cx.listener(
                        move |view, _ev: &ClickEvent, window, cx| {
                            cx.stop_propagation();
                            view.workspace_menu_open = false;
                            view.ask_prompt(
                                PromptRequest {
                                    label: "Rename workspace".into(),
                                    initial: rename_target.clone(),
                                    placeholder: "Workspace name".into(),
                                    confirm_label: "Rename".into(),
                                    action: PromptAction::RenameWorkspace(rename_target.clone()),
                                },
                                window,
                                cx,
                            );
                        },
                    )),
                );
            // The last workspace cannot go (the store refuses it too).
            if can_delete {
                actions = actions.child(row_action(format!("ws-delete-{name}"), "lucide/trash-2", theme.red).on_click(
                    cx.listener(move |view, _ev: &ClickEvent, _w, cx| {
                        cx.stop_propagation();
                        view.workspace_menu_open = false;
                        view.feedback.update(cx, |feedback, _| {
                            feedback.ask_confirm(
                                format!("Delete workspace \"{delete_target}\"? Its tab list is removed; repositories on disk stay."),
                                "Delete",
                                ConfirmAction::DeleteWorkspace(delete_target.clone()),
                            )
                        });
                        cx.notify();
                    }),
                ));
            }
            column = column.child(
                div()
                    .id(SharedString::from(format!("ws-{name}")))
                    .group(WORKSPACE_ROW_GROUP)
                    // Drag a row onto another to reorder (WorkspaceButton.vue drag handlers).
                    .on_drag(DraggedWorkspace { index, name: name.clone() }, |drag, _offset, _window, cx| {
                        cx.new(|_| drag.clone())
                    })
                    .drag_over::<DraggedWorkspace>(move |style, _, _, _| style.bg(drop_hover))
                    .on_drop(move |drag: &DraggedWorkspace, _window, cx| {
                        drop_entity.update(cx, |view, cx| {
                            view.workspaces.update(cx, |workspaces, _| workspaces.reorder(drag.index, index));
                            cx.notify();
                        });
                    })
                    .h(px(30.0))
                    .px(px(10.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .bg(if is_active {
                        theme.surface_selected
                    } else {
                        theme::with_alpha(theme.surface_0, 0.0)
                    })
                    .hover(move |style| style.bg(theme.surface_hover))
                    .text_color(if is_active {
                        theme.text
                    } else {
                        theme.text_secondary
                    })
                    .on_click(cx.listener(move |view, _ev: &ClickEvent, _w, cx| {
                        view.switch_workspace(target.clone(), cx);
                    }))
                    .child(div().w(px(16.0)).child(if is_active {
                        icon("lucide/check", 14.0, theme.teal)
                    } else {
                        icon("lucide/plus", 1.0, theme.surface_0)
                    }))
                    .child(div().flex_1().min_w_0().text_size(px(13.0 * scale)).child(name.clone()))
                    .child(actions),
            );
        }
        column = column.child(
            div()
                .id("ws-add")
                .h(px(30.0))
                .px(px(10.0))
                .rounded_full()
                .flex()
                .items_center()
                .gap_2()
                .cursor_pointer()
                .hover(move |style| style.bg(theme.surface_hover))
                .text_color(theme.text_secondary)
                .on_click(cx.listener(|view, _ev: &ClickEvent, window, cx| {
                    view.workspace_menu_open = false;
                    view.ask_prompt(
                        PromptRequest {
                            label: "New workspace name".into(),
                            initial: String::new(),
                            placeholder: "Workspace name".into(),
                            confirm_label: "Add".into(),
                            action: PromptAction::AddWorkspace,
                        },
                        window,
                        cx,
                    );
                }))
                .child(icon("lucide/plus", 14.0, theme.text_muted))
                .child(
                    div()
                        .text_size(px(13.0 * scale))
                        .child("New workspace".to_string()),
                ),
        );

        div()
            .absolute()
            .occlude()
            .left(px(8.0))
            .top(px(52.0))
            .w(px(260.0))
            .bg(theme.surface_1)
            .border_1()
            .border_color(theme.line)
            .rounded(px(theme.radius_card.max(8.0)))
            .p(px(6.0))
            .child(column)
    }

    fn open_menu(&self, cx: &mut Context<Self>, theme: &Theme, scale: f32) -> impl IntoElement {
        let ui = self.ui.read(cx);
        let platform = ShortcutPlatform::current();
        let open_combo = shortcuts::format_combo(&shortcuts::effective_combo(
            &ui.shortcut_overrides,
            shortcuts::CustomShortcutId::OpenRepo,
            platform,
        ));
        let clone_combo = shortcuts::format_combo(&shortcuts::effective_combo(
            &ui.shortcut_overrides,
            shortcuts::CustomShortcutId::CloneRepo,
            platform,
        ));

        let row = |cx: &mut Context<Self>,
                   id: &'static str,
                   icon_name: &'static str,
                   label: &'static str,
                   hint: String,
                   clone: bool| {
            div()
                .id(SharedString::from(id.to_string()))
                .h(px(34.0))
                .px(px(10.0))
                .rounded_full()
                .flex()
                .items_center()
                .gap_2()
                .cursor_pointer()
                .hover(move |style| style.bg(theme.surface_hover))
                .text_color(theme.text_secondary)
                .child(icon(icon_name, 16.0, theme.text_muted))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(13.0 * scale))
                        .child(label.to_string()),
                )
                .child(kbd(theme, &hint))
                .on_click(cx.listener(move |view, _ev: &ClickEvent, window, cx| {
                    view.open_menu_open = false;
                    if clone {
                        view.on_clone_repo(&CloneRepo, window, cx);
                    } else {
                        view.on_open_repo(&OpenRepo, window, cx);
                    }
                }))
        };
        div()
            .absolute()
            .occlude()
            .right(px(8.0))
            .top(px(52.0))
            .w(px(260.0))
            .bg(theme.surface_1)
            .border_1()
            .border_color(theme.line)
            .rounded(px(theme.radius_card.max(8.0)))
            .p(px(6.0))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(row(
                cx,
                "open-menu-local",
                "catppuccin/folder",
                "Open from local",
                open_combo,
                false,
            ))
            .child(row(
                cx,
                "open-menu-clone",
                "codicon/cloud-download",
                "Clone from URL",
                clone_combo,
                true,
            ))
    }

    fn empty_state(&self, cx: &mut Context<Self>, theme: &Theme, scale: f32) -> impl IntoElement {
        let ui = self.ui.read(cx);
        let platform = ShortcutPlatform::current();
        let open_combo = shortcuts::format_combo(&shortcuts::effective_combo(
            &ui.shortcut_overrides,
            shortcuts::CustomShortcutId::OpenRepo,
            platform,
        ));
        let clone_combo = shortcuts::format_combo(&shortcuts::effective_combo(
            &ui.shortcut_overrides,
            shortcuts::CustomShortcutId::CloneRepo,
            platform,
        ));
        let palette_combo = shortcuts::format_combo(&shortcuts::effective_combo(
            &ui.shortcut_overrides,
            shortcuts::CustomShortcutId::CommandPalette,
            platform,
        ));

        let ws_name = self.workspaces.read(cx).active.clone();

        let card = |cx: &mut Context<Self>,
                    id: &'static str,
                    icon_name: &'static str,
                    title: &'static str,
                    sub: &'static str,
                    hint: String,
                    clone: bool| {
            div()
                .id(SharedString::from(id.to_string()))
                .w(px(260.0))
                .p(px(16.0))
                .rounded(px(theme.radius_card))
                .bg(theme.surface_1)
                .border_1()
                .border_color(theme.line_soft)
                .flex()
                .flex_col()
                .items_start()
                .gap(px(10.0))
                .cursor_pointer()
                .hover(move |style| {
                    style
                        .bg(theme::mix(theme.surface_1, theme.teal, 0.06))
                        .border_color(theme::tint(theme.teal, 0.45))
                })
                .on_click(cx.listener(move |view, _ev: &ClickEvent, window, cx| {
                    if clone {
                        view.on_clone_repo(&CloneRepo, window, cx);
                    } else {
                        view.on_open_repo(&OpenRepo, window, cx);
                    }
                }))
                .child(
                    div()
                        .size(px(40.0))
                        .rounded_full()
                        .bg(theme::tint(theme.teal, 0.14))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(icon_name, 20.0, theme.teal)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(
                            div()
                                .text_size(px(13.0 * scale))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child(title.to_string()),
                        )
                        .child(
                            div()
                                .text_size(px(11.0 * scale))
                                .line_height(px(16.0 * scale))
                                .text_color(theme.text_muted)
                                .child(sub.to_string()),
                        ),
                )
                .child(kbd(theme, &hint))
        };

        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(10.0))
            .p(px(24.0))
            .child(
                div()
                    .mb(px(6.0))
                    .child(img(LOGO_PATH).w(px(72.0)).h(px(72.0)).rounded(px(14.0))),
            )
            .child(
                div()
                    .text_size(px(16.0 * scale))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child("Welcome to Git Cano".to_string()),
            )
            .child(
                div()
                    .mb(px(10.0))
                    .text_size(px(13.0 * scale))
                    .text_color(theme.text_muted)
                    .child("Open a repository to see its graph, changes and branches.".to_string()),
            )
            .child(
                div()
                    .flex()
                    .gap(px(12.0))
                    .child(card(
                        cx,
                        "empty-open",
                        "catppuccin/folder-open",
                        "Open from local",
                        "Pick a folder that is already a Git repository",
                        open_combo,
                        false,
                    ))
                    .child(card(
                        cx,
                        "empty-clone",
                        "codicon/cloud-download",
                        "Clone from URL",
                        "Copy a remote repository to this computer",
                        clone_combo,
                        true,
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .mt(px(10.0))
                    .child(
                        div()
                            .text_size(px(10.0 * scale))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(theme.text_muted)
                            .child("WORKSPACE".to_string()),
                    )
                    .child(
                        div()
                            .id("empty-workspace-btn")
                            .h(px(32.0))
                            .px(px(10.0))
                            .rounded_full()
                            .bg(theme::tint(theme.teal, 0.10))
                            .border_1()
                            .border_color(theme::tint(theme.teal, 0.35))
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .cursor_pointer()
                            .hover(move |style| {
                                style.bg(theme::tint(theme.teal, 0.18)).border_color(theme.teal)
                            })
                            .on_click(cx.listener(|view, _ev: &ClickEvent, _w, cx| {
                                view.workspace_menu_open = !view.workspace_menu_open;
                                view.open_menu_open = false;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .text_size(px(12.0 * scale))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text)
                                    .child(ws_name),
                            )
                            .child(icon("lucide/chevron-down", 14.0, theme.text_muted)),
                    ),
            )
            .child(
                div()
                    .mt(px(10.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(px(11.0 * scale))
                    .text_color(theme.text_muted)
                    .child("Press".to_string())
                    .child(kbd(theme, &palette_combo))
                    .child("for every command".to_string()),
            )
    }

    /// Three-column shell: sidebar slot (Phase 5), commit graph (Phase 2), Changes panel (Phase 3).
    /// Panel widths come from the persisted ui settings; drag splitters land with their panels (Phase 5).
    ///
    /// A child view entity measures at its content width inside a flex row or an absolutely
    /// positioned box (GPUI 0.3 does not resolve flex grow/shrink or left+right stretch through
    /// the view boundary), which pushed the right panel off-screen. So the graph column gets an
    /// explicit pixel width derived from the window bounds and the two known panel widths.
    fn shell_columns(&self, cx: &mut Context<Self>, theme: &Theme, _scale: f32, window_width: f32) -> impl IntoElement {
        let ui = self.ui.read(cx);
        let inner_width = (window_width - 12.0).max(0.0);
        let widths = compute_panel_widths(window_width, ui.sidebar_width, ui.right_panel_width);
        let sidebar_w = if ui.sidebar_mini { 64.0 } else { widths.sidebar };
        let right_w = widths.right;
        let graph_w = (inner_width - sidebar_w - right_w - 12.0).max(200.0);
        let show_sidebar_splitter = !ui.sidebar_mini;
        let card_shadow = vec![
            gpui::BoxShadow::new(px(0.0), px(3.0), theme.shadow).blur_radius(px(14.0)),
        ];
        // A drag starts from the width on screen (it may be squeezed below the stored one in a narrow window).
        let splitter = |cx: &mut Context<Self>, side: PanelSide, x: f32, start_width: f32| {
            div()
                .id(match side {
                    PanelSide::Sidebar => "splitter-sidebar",
                    PanelSide::Right => "splitter-right",
                })
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(x))
                .w(px(6.0))
                .rounded(px(5.0))
                .cursor_col_resize()
                .hover(move |style| style.bg(theme::tint(theme.teal, 0.35)))
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(move |view, ev: &gpui::MouseDownEvent, _w, cx| {
                        // One settings write for the whole drag instead of one per mouse move.
                        view.ui.update(cx, |ui, _| ui.begin_burst());
                        view.panel_resize = Some(PanelResize { side, start_x: ev.position.x.as_f32(), start_width });
                        cx.notify();
                    }),
                )
        };
        let sidebar_splitter = show_sidebar_splitter.then(|| splitter(cx, PanelSide::Sidebar, sidebar_w, sidebar_w));
        let right_splitter = splitter(cx, PanelSide::Right, sidebar_w + 6.0 + graph_w, right_w);
        // While dragging, a window-wide layer keeps receiving moves and the release even off the 5px handle.
        let drag_layer = self.panel_resize.is_some().then(|| {
            div()
                .id("splitter-drag-layer")
                .absolute()
                .inset_0()
                .occlude()
                .cursor_col_resize()
                .on_mouse_move(cx.listener(|view, ev: &gpui::MouseMoveEvent, _w, cx| {
                    let Some(resize) = view.panel_resize else { return };
                    let delta = ev.position.x.as_f32() - resize.start_x;
                    view.ui.update(cx, |ui, _| {
                        match resize.side {
                            PanelSide::Sidebar => {
                                ui.sidebar_width = (resize.start_width + delta).round().clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH);
                            }
                            PanelSide::Right => {
                                ui.right_panel_width =
                                    (resize.start_width - delta).round().clamp(RIGHT_PANEL_MIN_WIDTH, RIGHT_PANEL_MAX_WIDTH);
                            }
                        }
                        // Inside the burst this only marks dirty; `end_burst` writes once on release.
                        ui.save();
                    });
                    cx.notify();
                }))
                .on_mouse_up(
                    gpui::MouseButton::Left,
                    cx.listener(|view, _ev: &gpui::MouseUpEvent, _w, cx| {
                        view.panel_resize = None;
                        view.ui.update(cx, |ui, _| ui.end_burst());
                        cx.notify();
                    }),
                )
        });
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .mt(px(6.0))
            .flex()
            .child(
                div()
                    .flex_none()
                    .w(px(sidebar_w))
                    .h_full()
                    .bg(theme.surface_0)
                    .border_1()
                    .border_color(theme.line_soft)
                    .rounded(px(theme.radius_card))
                    .overflow_hidden()
                    .shadow(card_shadow.clone())
                    .child(self.sidebar.clone()),
            )
            .child(div().flex_none().w(px(6.0)).h_full())
            .child(
                div()
                    .flex_none()
                    .w(px(graph_w))
                    .h_full()
                    .bg(theme.surface_1)
                    .border_1()
                    .border_color(theme.line_soft)
                    .rounded(px(theme.radius_card))
                    .overflow_hidden()
                    .shadow(card_shadow.clone())
                    .child(self.graph.clone()),
            )
            .child(div().flex_none().w(px(6.0)).h_full())
            .child(
                div()
                    .flex_none()
                    .w(px(right_w))
                    .h_full()
                    .bg(theme.surface_1)
                    .border_1()
                    .border_color(theme.line_soft)
                    .rounded(px(theme.radius_card))
                    .overflow_hidden()
                    .shadow(card_shadow)
                    .child(self.changes.clone()),
            )
            .children(sidebar_splitter)
            .child(right_splitter)
            .children(drag_layer)
    }

    fn toasts_overlay(
        &self,
        cx: &mut Context<Self>,
        theme: &Theme,
        scale: f32,
    ) -> impl IntoElement {
        let toasts = self.feedback.read(cx).toasts.clone();
        let mut column = div().flex().flex_col().items_center().gap(px(10.0));
        for toast in &toasts {
            let accent = match toast.kind {
                ToastKind::Success => theme.green,
                ToastKind::Warning => theme.orange,
                ToastKind::Info => theme.teal,
                ToastKind::Fetch => theme.orange,
                ToastKind::Pull => theme.blue,
                ToastKind::Push => theme.green,
                ToastKind::Stash => theme.purple,
            };
            let id = toast.id;
            let action_label = toast.action_label.clone();
            let mut row = div()
                .id(SharedString::from(format!("toast-{id}")))
                .min_h(px(38.0))
                .p(px(4.0))
                .rounded(px(20.0))
                .bg(theme.toast_bg)
                .border_1()
                .border_color(theme.toast_border)
                .shadow(vec![
                    gpui::BoxShadow::new(px(0.0), px(12.0), theme.shadow).blur_radius(px(40.0)),
                ])
                .flex()
                .items_center()
                .gap(px(2.0))
                .child(
                    div()
                        .flex_none()
                        .h(px(28.0))
                        .px(px(11.0))
                        .rounded_full()
                        .bg(theme::tint(accent, 0.14))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(icon(toast.kind.icon(), 13.0, accent))
                        .child(
                            div()
                                .text_size(px(12.0 * scale))
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(accent)
                                .child(toast.kind.label().to_string()),
                        ),
                )
                .child(
                    div()
                        .px(px(10.0))
                        .text_size(px(12.0 * scale))
                        .line_height(px(17.0 * scale))
                        .text_color(theme.text)
                        .child(toast.message.clone()),
                );
            if let Some(label) = action_label {
                let toast_id = id;
                row = row
                    .child(div().flex_none().w(px(1.0)).h(px(16.0)).bg(theme.line_soft))
                    .child(
                        div()
                            .id(SharedString::from(format!("toast-action-{id}")))
                            .h(px(28.0))
                            .px(px(11.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .text_color(accent)
                            .font_weight(gpui::FontWeight::BOLD)
                            .hover(move |style| style.bg(theme::tint(accent, 0.14)))
                            .on_click(cx.listener(move |view, _ev: &ClickEvent, _w, cx| {
                                let pin = view
                                    .feedback
                                    .update(cx, |feedback, _| feedback.take_undo(toast_id));
                                view.feedback
                                    .update(cx, |feedback, _| feedback.dismiss(toast_id));
                                if let Some((repo, journal_id)) = pin {
                                    view.run_undo(cx, repo, journal_id);
                                }
                                cx.notify();
                            }))
                            .child(div().text_size(px(12.0 * scale)).child(label)),
                    );
            }
            row = row.child(
                div()
                    .id(SharedString::from(format!("toast-close-{id}")))
                    .flex_none()
                    .size(px(28.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme::tint(theme.red, 0.16)))
                    .on_click(cx.listener(move |view, _ev: &ClickEvent, _w, cx| {
                        view.feedback.update(cx, |feedback, _| feedback.dismiss(id));
                        cx.notify();
                    }))
                    .child(icon(
                        "lucide/x",
                        13.0,
                        theme::with_alpha(theme.text_muted, 0.4),
                    )),
            );
            column = column.child(row);
        }
        div()
            .absolute()
            .top(px(10.0))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(column)
    }

    fn error_dialog_modal(&self, cx: &mut Context<Self>, theme: &Theme, scale: f32) -> Option<Div> {
        let message = self.feedback.read(cx).error_dialog.clone()?;
        let lines: Vec<&str> = message
            .lines()
            .map(|l| l.trim_end())
            .filter(|l| !l.trim().is_empty())
            .collect();
        // Port of `parseErrorMessage` (utils/errorParts.ts), simplified: the first
        // `fatal:`/`error:` line wins the title (progress lines precede it in git stderr);
        // without one, the first line is the title. Remaining lines minus `Aborting` are the body.
        let title_index = lines
            .iter()
            .position(|l| {
                let t = l.trim().to_ascii_lowercase();
                t.starts_with("error:") || t.starts_with("fatal:")
            })
            .unwrap_or(0);
        let (title, body): (String, String) = match lines.get(title_index) {
            Some(first) => {
                let mut stripped = first.trim();
                loop {
                    let lower = stripped.to_ascii_lowercase();
                    let prefix = ["error:", "fatal:", "hint:", "warning:"]
                        .iter()
                        .find(|p| lower.starts_with(**p));
                    match prefix {
                        Some(p) => stripped = stripped[p.len()..].trim(),
                        None => break,
                    }
                }
                let title = stripped.trim_end_matches(':').trim();
                let title = if title.is_empty() { first.trim() } else { title }.to_string();
                let body = lines
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != title_index)
                    .map(|(_, l)| l.trim())
                    .filter(|l| !l.is_empty() && *l != "Aborting" && *l != "Aborting.")
                    .collect::<Vec<_>>()
                    .join("\n");
                (title, body)
            }
            None => ("Error".to_string(), String::new()),
        };
        let mut card = modal_card(theme, &title, 480.0);
        if !body.is_empty() {
            card = card.child(
                modal_body().child(
                    div()
                        .id("error-body-scroll")
                        .text_size(px(13.0 * scale))
                        .line_height(px(20.0 * scale))
                        .text_color(theme.text_secondary)
                        .child(body),
                ),
            );
        }
        card = card.child(modal_actions(theme).child(
            button(theme, "error-close", "Close", BtnKind::Primary).on_click(cx.listener(
                |view, _ev: &ClickEvent, _w, cx| {
                    view.feedback
                        .update(cx, |feedback, _| feedback.close_error_dialog());
                    cx.notify();
                },
            )),
        ));
        Some(modal_overlay(theme, card))
    }

    fn confirm_modal(&self, cx: &mut Context<Self>, theme: &Theme, scale: f32) -> Option<Div> {
        let request = self.feedback.read(cx).confirm.clone()?;
        let card = modal_card(theme, "Confirm", 480.0)
            .key_context("ConfirmDialog")
            .child(
                modal_body().child(
                    div()
                        .text_size(px(13.0 * scale))
                        .line_height(px(20.0 * scale))
                        .text_color(theme.text_secondary)
                        .child(request.message.clone()),
                ),
            )
            .child(
                modal_actions(theme)
                    .child(
                        button(theme, "confirm-cancel", "Cancel", BtnKind::Ghost).on_click(
                            cx.listener(|view, _ev: &ClickEvent, _w, cx| {
                                view.feedback.update(cx, |feedback, _| {
                                    feedback.take_confirm();
                                });
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        button(theme, "confirm-ok", &request.confirm_label, BtnKind::Danger)
                            .on_click(cx.listener(|view, _ev: &ClickEvent, _w, cx| {
                                view.on_confirm_yes(&ConfirmYes, _w, cx);
                            })),
                    ),
            );
        Some(modal_overlay(theme, card))
    }

    fn text_field(&self, theme: &Theme, input: Entity<TextInput>, height: f32) -> Div {
        div()
            .h(px(height))
            .bg(theme.surface_1)
            .border_1()
            .border_color(theme.line_soft)
            .rounded(px(theme.radius_pill))
            .px(px(12.0))
            .flex()
            .items_center()
            .child(input)
    }

    fn prompt_modal(&self, cx: &mut Context<Self>, theme: &Theme, scale: f32) -> Option<Div> {
        let request = self.feedback.read(cx).prompt.clone()?;
        let label = request.label.clone();
        let confirm_label = request.confirm_label.clone();
        let card = modal_card(theme, &label, 400.0)
            .key_context("PromptDialog")
            .child(modal_body().child(self.text_field(theme, self.prompt_input.clone(), 28.0)))
            .child(
                modal_actions(theme)
                    .child(
                        button(theme, "prompt-cancel", "Cancel", BtnKind::Ghost).on_click(
                            cx.listener(|view, _ev: &ClickEvent, _w, cx| {
                                view.on_prompt_cancel(&PromptCancel, _w, cx);
                            }),
                        ),
                    )
                    .child(
                        button(theme, "prompt-ok", &confirm_label, BtnKind::Primary).on_click(
                            cx.listener(|view, _ev: &ClickEvent, _w, cx| {
                                view.on_prompt_submit(&PromptSubmit, _w, cx);
                            }),
                        ),
                    ),
            );
        let _ = scale;
        Some(modal_overlay(theme, card))
    }

    fn clone_modal(&self, cx: &mut Context<Self>, theme: &Theme, scale: f32) -> Option<Div> {
        if !self.clone_open {
            return None;
        }
        let url = self.clone_url.read(cx).value().trim().to_string();
        let folder = if url.is_empty() {
            String::new()
        } else {
            cano_core::clone_name::sanitize(&cano_core::clone_name::extract_repo_folder_name(&url))
        };
        let dest_label = self
            .clone_dest
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Choose a destination folder".to_string());
        let card = modal_card(theme, "Clone repository", 400.0)
            .child(
                modal_body()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(11.0 * scale))
                                    .text_color(theme.text_muted)
                                    .child("Repository URL".to_string()),
                            )
                            .child(self.text_field(theme, self.clone_url.clone(), 28.0)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(11.0 * scale))
                                    .text_color(theme.text_muted)
                                    .child("Destination".to_string()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .truncate()
                                            .text_size(px(12.0 * scale))
                                            .text_color(theme.text_secondary)
                                            .child(dest_label),
                                    )
                                    .child(
                                        button(theme, "clone-browse", "Browse…", BtnKind::Ghost)
                                            .on_click(cx.listener(|view, _ev: &ClickEvent, _w, cx| {
                                                view.pick_clone_dest(cx);
                                            })),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(11.0 * scale))
                            .text_color(theme.text_muted)
                            .child(if folder.is_empty() {
                                "Folder name follows the URL".to_string()
                            } else {
                                format!("Will clone into: {folder}")
                            }),
                    ),
            )
            .child(
                modal_actions(theme)
                    .child(
                        button(theme, "clone-cancel", "Cancel", BtnKind::Ghost).on_click(
                            cx.listener(|view, _ev: &ClickEvent, _w, cx| {
                                view.clone_open = false;
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        button(
                            theme,
                            "clone-do",
                            if self.clone_busy {
                                "Cloning…"
                            } else {
                                "Clone"
                            },
                            BtnKind::Primary,
                        )
                        .on_click(cx.listener(|view, _ev: &ClickEvent, _w, cx| {
                            view.do_clone(cx);
                        })),
                    ),
            );
        Some(modal_overlay(theme, card))
    }

    fn shortcuts_modal(&self, cx: &mut Context<Self>, theme: &Theme, scale: f32) -> Div {
        let ui = self.ui.read(cx).clone();
        let platform = ShortcutPlatform::current();
        let platform_label = match platform {
            ShortcutPlatform::Mac => "macOS",
            ShortcutPlatform::Win => "Windows",
        };
        // Group icon chips keep the Vue modal's accent per group.
        let group_color = |group: &str| -> Hsla {
            match group {
                "sync" => theme.green,
                "repo" => theme.blue,
                "terminal" => theme.teal,
                "views" => theme.purple,
                _ => theme.orange,
            }
        };
        let mut any_custom = false;
        let mut columns = div().flex().gap_5().flex_1().min_h_0();
        // Layout: Sync + Terminal (with scope note) left, Repository + Views + General right.
        let left_groups = ["sync", "terminal"];
        let render_group = |_cx: &mut Context<Self>, gid: &str, glabel: &str, any_custom: &mut bool| -> Div {
            let defs: Vec<_> = shortcuts::SHORTCUTS.iter().filter(|d| d.group == gid).collect();
            let accent = group_color(gid);
            let mut group_div = div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .p(px(4.0))
                .pb(px(8.0))
                .bg(theme.surface_0)
                .border_1()
                .border_color(theme.line_soft)
                .rounded(px(theme.radius_card))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .h(px(38.0))
                        .px(px(12.0))
                        .child(
                            div()
                                .flex_none()
                                .size(px(26.0))
                                .rounded_full()
                                .bg(theme::tint(accent, 0.16))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon(
                                    match gid {
                                        "sync" => "lucide/refresh-cw",
                                        "repo" => "lucide/git-branch",
                                        "terminal" => "lucide/terminal",
                                        "views" => "lucide/maximize",
                                        _ => "lucide/cog",
                                    },
                                    13.0,
                                    accent,
                                )),
                        )
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(13.0 * scale))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child(glabel.to_string()),
                        )
                        .child(
                            div()
                                .text_size(px(11.0 * scale))
                                .text_color(theme.text_muted)
                                .child(defs.len().to_string()),
                        ),
                );
            for def in defs {
                let (combos, is_custom) = match shortcuts::CustomShortcutId::from_id(def.id) {
                    Some(id) => {
                        let effective = shortcuts::effective_combo(&ui.shortcut_overrides, id, platform);
                        let mut list = vec![shortcuts::format_combo(&effective)];
                        if let Some(alias) = shortcuts::sync_alias(id) {
                            list.push(shortcuts::format_combo(alias));
                        }
                        (list, effective != id.default_combo())
                    }
                    None => {
                        let list: Vec<String> = match platform {
                            ShortcutPlatform::Mac => def.mac.iter().map(|s| s.to_string()).collect(),
                            ShortcutPlatform::Win => def.win.iter().map(|s| s.to_string()).collect(),
                        };
                        (list, false)
                    }
                };
                if is_custom {
                    *any_custom = true;
                }
                group_div = group_div.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_size(px(12.0 * scale))
                                        .text_color(theme.text_secondary)
                                        .child(def.label.to_string()),
                                )
                                .child(if is_custom {
                                    div()
                                        .size(px(7.0))
                                        .rounded_full()
                                        .bg(theme.orange)
                                        .into_any_element()
                                } else {
                                    div().into_any_element()
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .children(combos.iter().map(|c| kbd(theme, c).into_any_element())),
                        ),
                );
            }
            if gid == "terminal" {
                group_div = group_div.child(
                    div()
                        .text_size(px(11.0 * scale))
                        .text_color(theme.text_muted)
                        .child("Terminal keys apply while the keyboard is inside a terminal panel.".to_string()),
                );
            }
            group_div
        };
        let mut left = div().flex_1().min_w_0().flex().flex_col().gap_4();
        let mut right = div().flex_1().min_w_0().flex().flex_col().gap_4();
        for (gid, glabel) in shortcuts::SHORTCUT_GROUPS {
            if left_groups.contains(&gid) {
                left = left.child(render_group(cx, gid, glabel, &mut any_custom));
            } else {
                right = right.child(render_group(cx, gid, glabel, &mut any_custom));
            }
        }
        columns = columns.child(left).child(right);
        let body = div()
            .id("shortcuts-rows")
            .flex_1()
            .min_h_0()
            .max_h(px(460.0))
            .overflow_y_scroll()
            .child(columns);
        let mut footer = div().flex().items_center().gap_2();
        if any_custom {
            footer = footer.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(div().size(px(7.0)).rounded_full().bg(theme.orange))
                    .child(
                        div()
                            .text_size(px(11.0 * scale))
                            .text_color(theme.text_muted)
                            .child("customized shortcut".to_string()),
                    ),
            );
        }
        footer = footer
            .child(div().flex_1())
            .child(
                button(theme, "shortcuts-edit", "Edit in Settings", BtnKind::Ghost).on_click(cx.listener(
                    |view, _ev: &ClickEvent, window, cx| {
                        view.shortcuts_open = false;
                        view.open_settings_tab(SettingsTabKind::Shortcuts, window, cx);
                    },
                )),
            )
            .child(
                button(theme, "shortcuts-close", "Done", BtnKind::Primary).on_click(cx.listener(
                    |view, _ev: &ClickEvent, _w, cx| {
                        view.shortcuts_open = false;
                        cx.notify();
                    },
                )),
            );
        let platform_pill = div()
            .px(px(8.0))
            .py(px(2.0))
            .rounded_full()
            .bg(theme.surface_2)
            .border_1()
            .border_color(theme.line)
            .text_size(px(11.0 * scale))
            .text_color(theme.text_secondary)
            .child(platform_label.to_string());
        let card = modal_card(theme, "Keyboard shortcuts", 840.0)
            .child(
                div()
                    .px(px(24.0))
                    .py(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(div().flex().justify_end().child(platform_pill))
                    .child(body),
            )
            .child(
                modal_actions(theme)
                    .items_center()
                    .child(footer),
            );
        modal_overlay(theme, card)
    }
}

impl Render for RootView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let window_width = window.bounds().size.width.to_i32() as f32;
        let theme = theme::active(cx);
        let scale = self.scale(cx);
        let has_repos = !self.repos.read(cx).tabs.is_empty();
        let loading = self.repos.read(cx).loading;

        // GPUI drops keydowns entirely while nothing is focused (startup, or right after
        // opening a repo from a mouse-only path), which would dead-end Ctrl+F/Escape.
        // Focus the root once so every key has a bubble path through the app shell.
        if !self.root_focused {
            self.root_focused = true;
            window.focus(&self.root_focus.clone(), cx);
            // First launch after an update: a non-blank last-seen version that
            // differs from the running one opens What's new once (App.vue rule).
            // A blank value is a fresh install and never opens it.
            let current = env!("CARGO_PKG_VERSION").to_string();
            let mut should_open = false;
            self.ui.update(cx, |ui, _| {
                should_open = !ui.last_seen_version.is_empty() && ui.last_seen_version != current;
                if ui.last_seen_version != current {
                    ui.last_seen_version.clone_from(&current);
                    ui.save();
                }
            });
            if should_open {
                let changelog = self.changelog.clone();
                changelog.update(cx, |m, cx| m.open(window, cx));
            }
        }
        let mut root = div()
            .id("app-root")
            .track_focus(&self.root_focus.clone())
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .p(px(6.0))
            .bg(theme.canvas)
            .text_color(theme.text)
            .font(theme.ui_font())
            .text_size(px(13.0 * scale))
            .on_key_down(cx.listener(|view, ev: &KeyDownEvent, _w, cx| {
                if ev.keystroke.key != "escape" {
                    return;
                }
                // Feedback modals own Escape through their key-context actions; don't steal it.
                let fb = view.feedback.read(cx);
                if fb.error_dialog.is_some() || fb.confirm.is_some() || fb.prompt.is_some() {
                    return;
                }
                // Overlay cards don't reliably hold focus, so Escape routing lives here:
                // close only the topmost overlay (preview > blame > history > diff).
                cx.stop_propagation();
                if view.palette.read(cx).is_open() {
                    view.palette.update(cx, |v, cx| v.close(cx));
                } else if view.changelog.read(cx).is_open() {
                    view.changelog.update(cx, |v, cx| v.close(cx));
                } else if view.rebase.read(cx).is_open() {
                    view.rebase.update(cx, |v, cx| v.close(cx));
                } else if view.squash.read(cx).is_open() {
                    view.squash.update(cx, |v, cx| v.close(cx));
                } else if view.reflog.read(cx).is_open() {
                    view.reflog.update(cx, |v, cx| v.close(cx));
                } else if view.graph_settings.read(cx).is_open() {
                    view.graph_settings.update(cx, |v, cx| v.close(cx));
                } else if view.settings.read(cx).is_open() {
                    view.settings.update(cx, |v, cx| v.close(cx));
                } else if view.menu.read(cx).is_open() {
                    view.menu.update(cx, |v, cx| {
                        v.close(cx);
                    });
                } else if view.preview.read(cx).is_open() {
                    view.preview.update(cx, |v, cx| v.close(cx));
                } else if view.blame.read(cx).is_open() {
                    view.blame.update(cx, |v, cx| v.close(cx));
                } else if view.history.read(cx).is_open() {
                    view.history.update(cx, |v, cx| v.close(cx));
                } else if view.conflict.read(cx).is_open() {
                    view.conflict.update(cx, |v, cx| v.close(cx));
                } else if view.sidebar.update(cx, |v, cx| v.close_peek(cx)) {
                    // The mini sidebar's peek panel (App.vue onSidebarHostEscape).
                } else {
                    view.diff.update(cx, |v, cx| {
                        v.handle_escape(cx);
                    });
                }
                cx.notify();
            }))
            .on_action(cx.listener(Self::on_open_repo))
            .on_action(cx.listener(Self::on_clone_repo))
            .on_action(cx.listener(Self::on_close_tab))
            .on_action(cx.listener(Self::on_toggle_mini_sidebar))
            .on_action(cx.listener(Self::on_search_commits))
            .on_action(cx.listener(Self::on_open_settings))
            .on_action(cx.listener(Self::on_command_palette))
            .on_action(cx.listener(Self::on_show_shortcuts))
            .on_action(cx.listener(Self::on_zoom_in))
            .on_action(cx.listener(Self::on_zoom_out))
            .on_action(cx.listener(Self::on_zoom_reset))
            .on_action(cx.listener(Self::on_prompt_submit))
            .on_action(cx.listener(Self::on_prompt_cancel))
            .on_action(cx.listener(Self::on_confirm_yes))
            .on_action(cx.listener(Self::on_confirm_no))
            .on_action(cx.listener(|view: &mut RootView, _: &Fetch, _w, cx| view.sync_fetch(cx)))
            .on_action(cx.listener(|view: &mut RootView, _: &Pull, _w, cx| view.sync_pull(cx)))
            .on_action(cx.listener(|view: &mut RootView, _: &Push, _w, cx| view.sync_push(cx)))
            .on_action(cx.listener(Self::on_toggle_terminal))
            .on_action(
                cx.listener(|view: &mut RootView, _: &FullscreenTop, _w, cx| {
                    view.toggle_top_fullscreen(_w, cx)
                }),
            )
            .on_action(cx.listener(Self::on_terminal_new_tab))
            .on_action(
                cx.listener(|view: &mut RootView, _: &TerminalTabNext, _w, cx| {
                    view.on_terminal_tab_cycle(_w, cx, 1)
                }),
            )
            .on_action(
                cx.listener(|view: &mut RootView, _: &TerminalTabPrev, _w, cx| {
                    view.on_terminal_tab_cycle(_w, cx, -1)
                }),
            )
            .on_action(
                cx.listener(|view: &mut RootView, _: &TerminalPaneLeft, _w, cx| {
                    view.on_noop_phase(_w, cx)
                }),
            )
            .on_action(
                cx.listener(|view: &mut RootView, _: &TerminalPaneRight, _w, cx| {
                    view.on_noop_phase(_w, cx)
                }),
            )
            .on_action(
                cx.listener(|view: &mut RootView, _: &TerminalPaneUp, _w, cx| {
                    view.on_noop_phase(_w, cx)
                }),
            )
            .on_action(
                cx.listener(|view: &mut RootView, _: &TerminalPaneDown, _w, cx| {
                    view.on_noop_phase(_w, cx)
                }),
            )
            .on_action(cx.listener(Self::on_terminal_rename))
            .on_action(cx.listener(Self::on_terminal_close_panel));

        if has_repos {
            root = root
                .child(self.tab_bar(cx, &theme, scale, window_width))
                .child(self.shell_columns(cx, &theme, scale, window_width));
        } else {
            root = root.child(self.empty_state(cx, &theme, scale));
        }

        // Terminal panel (Phase 6): docked strip floats over sidebar+graph
        // (full width adds the Changes column); expanded overlays under the
        // tab bar. Hide never unmounts shells — the store keeps the views.
        if has_repos {
            let ui_snap = self.ui.read(cx).clone();
            let terminals = self.terminals.read(cx);
            if let Some(repo) = self.repos.read(cx).active_path()
                && terminals.panel_visible(&repo)
            {
                let expanded = terminals.panel_expanded(&repo);
                let height = terminals.height;
                let right_panel_w = compute_panel_widths(window_width, ui_snap.sidebar_width, ui_snap.right_panel_width).right;
                let full = ui_snap.terminal_full_width;
                let mut wrap = div()
                    .id("terminal-overlay")
                    .absolute()
                    .occlude()
                    .child(self.terminals.clone());
                wrap = if expanded {
                    if full {
                        wrap.left(px(6.0)).right(px(6.0)).top(px(6.0)).bottom(px(6.0))
                    } else {
                        wrap.left(px(6.0))
                            .right(px(right_panel_w + 12.0))
                            .top(px(60.0))
                            .bottom(px(6.0))
                    }
                } else if full {
                    wrap.left(px(6.0)).right(px(6.0)).bottom(px(6.0)).h(px(height))
                } else {
                    wrap.left(px(6.0))
                        .right(px(right_panel_w + 12.0))
                        .bottom(px(6.0))
                        .h(px(height))
                };
                root = root.child(wrap);
            }
        }

        if loading {
            root = root.child(
                div()
                    .absolute()
                    .occlude()
                    .left_0()
                    .right_0()
                    .top_0()
                    .bottom_0()
                    .bg(theme::with_alpha(theme.canvas, 0.5))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .px(px(22.0))
                            .py(px(11.0))
                            .rounded_full()
                            .bg(theme::mix(theme.surface_2, theme.teal, 0.04))
                            .border_1()
                            .border_color(theme.line)
                            .text_size(px(14.0 * scale))
                            .text_color(theme.text_secondary)
                            .child("Loading repository…".to_string()),
                    ),
            );
        }

        if self.workspace_menu_open {
            root = root.child(self.workspace_menu(cx, &theme, scale));
        }
        if self.open_menu_open {
            root = root.child(self.open_menu(cx, &theme, scale));
        }

        root = root.child(self.toasts_overlay(cx, &theme, scale));

        // Diff-family overlays (Phase 4), stacked diff < history < blame < preview.
        if self.diff.read(cx).is_open() {
            root = root.child(self.diff.clone());
        }
        if self.history.read(cx).is_open() {
            root = root.child(self.history.clone());
        }
        if self.blame.read(cx).is_open() {
            root = root.child(self.blame.clone());
        }
        if self.preview.read(cx).is_open() {
            root = root.child(self.preview.clone());
        }
        if self.conflict.read(cx).is_open() {
            root = root.child(self.conflict.clone());
        }
        if self.menu.read(cx).is_open() {
            root = root.child(self.menu.clone());
        }

        if let Some(modal) = self.error_dialog_modal(cx, &theme, scale) {
            root = root.child(modal);
        }
        if let Some(modal) = self.confirm_modal(cx, &theme, scale) {
            root = root.child(modal);
        }
        if let Some(modal) = self.prompt_modal(cx, &theme, scale) {
            root = root.child(modal);
        }
        if let Some(modal) = self.clone_modal(cx, &theme, scale) {
            root = root.child(modal);
        }
        if self.settings.read(cx).is_open() {
            root = root.child(self.settings.clone());
        }
        if self.graph_settings.read(cx).is_open() {
            root = root.child(self.graph_settings.clone());
        }
        if self.reflog.read(cx).is_open() {
            root = root.child(self.reflog.clone());
        }
        if self.squash.read(cx).is_open() {
            root = root.child(self.squash.clone());
        }
        if self.rebase.read(cx).is_open() {
            root = root.child(self.rebase.clone());
        }
        if self.palette.read(cx).is_open() {
            root = root.child(self.palette.clone());
        }
        if self.changelog.read(cx).is_open() {
            root = root.child(self.changelog.clone());
        }
        if self.shortcuts_open {
            root = root.child(self.shortcuts_modal(cx, &theme, scale));
        }

        root
    }
}

/// Hover group of a workspace menu row; its hover reveals the rename/delete buttons.
const WORKSPACE_ROW_GROUP: &str = "ws-row";

/// Drag payload of a workspace menu row, also drawn as the drag preview pill.
#[derive(Clone)]
struct DraggedWorkspace {
    index: usize,
    name: String,
}

impl Render for DraggedWorkspace {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::active(cx);
        div()
            .px(px(10.0))
            .py(px(4.0))
            .rounded_full()
            .bg(theme.surface_2)
            .border_1()
            .border_color(theme.line)
            .text_size(px(13.0))
            .text_color(theme.text)
            .child(self.name.clone())
    }
}

#[derive(Clone, Copy)]
enum PanelSide {
    Sidebar,
    Right,
}

#[derive(Clone, Copy)]
struct PanelResize {
    side: PanelSide,
    start_x: f32,
    start_width: f32,
}
