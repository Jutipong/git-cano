//! Command palette (`CommandPalette.vue`, design B): borderless pill field
//! with a drill-in breadcrumb chip and a muted `repo · branch` context at its
//! end; one-line rows with the typed text highlighted green in the label; a
//! bottom detail bar for the active row. Idle shows grouped base commands;
//! typing folds them into one Commands section ahead of the query-driven
//! Open in / Repositories / Branches / Workspaces / AI / Settings sections
//! (outer sections capped at 8 hits, Settings flat by design).
//!
//! Deviations recorded in `docs/gpui-progress.md`: the section list renders
//! plain rows (no virtualization), and cross-workspace repo picks land on the
//! restored session's active tab when the target tab index is still pending.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::*;
use gpui::{
    App, ClickEvent, Context, Div, Entity, FocusHandle, Focusable, Hsla, IntoElement,
    KeyDownEvent, Render, SharedString, Stateful, Window, div, px,
};

use cano_core::state::AppState as CoreState;

use crate::runtime;
use crate::state::feedback::{ConfirmAction, Feedback, PromptAction, PromptRequest, SettingsTabKind, ToastKind};
use crate::state::repo::RepoStore;
use crate::state::shortcuts::{self, CustomShortcutId, ShortcutPlatform};
use crate::state::terminal::TerminalsStore;
use crate::state::ui::UiSettings;
use crate::state::workspace::Workspaces;
use crate::theme::{self, Theme};
use crate::ui::icon::icon;
use crate::ui::text_input::TextInput;
use crate::views::changes::ChangesPanel;
use crate::views::graph::GraphView;
use crate::views::ops::{self, OpDeps};
use crate::views::reflog::ReflogModal;
use crate::views::settings::SettingsModal;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PaletteMode {
    Commands,
    Repo,
    Branch,
    Workspace,
    Ai,
    OpenIn,
}

impl PaletteMode {
    fn chip_label(self) -> Option<&'static str> {
        match self {
            PaletteMode::Commands => None,
            PaletteMode::Repo => Some("Repo"),
            PaletteMode::Branch => Some("Branch"),
            PaletteMode::Workspace => Some("Workspace"),
            PaletteMode::Ai => Some("AI"),
            PaletteMode::OpenIn => Some("Open in"),
        }
    }

    fn placeholder(self, multiple_workspaces: bool) -> &'static str {
        match self {
            PaletteMode::Commands => "Type a command, repo, or setting…",
            PaletteMode::Repo => {
                if multiple_workspaces {
                    "Search repo or workspace…"
                } else {
                    "Search repo…"
                }
            }
            PaletteMode::Branch => "Search branch…",
            PaletteMode::Workspace => "Search workspace…",
            PaletteMode::Ai => "Search AI command…",
            PaletteMode::OpenIn => "Search app…",
        }
    }

    fn empty_text(self) -> &'static str {
        match self {
            PaletteMode::Commands => "No matches found",
            PaletteMode::Repo => "No matching repository",
            PaletteMode::Branch => "No matching branch",
            PaletteMode::Workspace => "No matching workspace",
            PaletteMode::Ai => "No matching command",
            PaletteMode::OpenIn => "No matching app",
        }
    }
}

#[derive(Clone)]
enum PaletteAction {
    SyncFetch,
    SyncPull,
    SyncPush,
    EnterMode(PaletteMode),
    OpenRepoPicker,
    CreateStash,
    OpenReflog,
    ToggleTerminal,
    ToggleMiniSidebar,
    KillAllTerminals,
    OpenSettings(Option<SettingsTabKind>),
    AiRun(&'static str),
    CheckoutBranch(String),
    ActivateRepoTab(usize),
    SwitchWorkspace(String),
    OpenRepoInWorkspace(String, String),
    OpenIn(&'static str),
    Noop,
}

#[derive(Clone)]
struct PaletteItem {
    id: String,
    label: String,
    description: String,
    group: Option<String>,
    icon: &'static str,
    accent: Option<Hsla>,
    hint: Option<String>,
    shortcut: Option<String>,
    current: bool,
    drill: bool,
    search_extra: String,
    action: PaletteAction,
}

impl PaletteItem {
    fn matches(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        self.label.to_lowercase().contains(&q) || self.search_extra.to_lowercase().contains(&q)
    }
}

pub struct PaletteDeps {
    pub repos: Entity<RepoStore>,
    pub ui: Entity<UiSettings>,
    pub workspaces: Entity<Workspaces>,
    pub feedback: Entity<Feedback>,
    pub graph: Entity<GraphView>,
    pub changes: Entity<ChangesPanel>,
    pub terminals: Entity<TerminalsStore>,
    pub settings: Entity<SettingsModal>,
    pub reflog: Entity<ReflogModal>,
    pub core: Arc<CoreState>,
    pub data_dir: PathBuf,
}

pub struct CommandPalette {
    repos: Entity<RepoStore>,
    ui: Entity<UiSettings>,
    workspaces: Entity<Workspaces>,
    feedback: Entity<Feedback>,
    graph: Entity<GraphView>,
    changes: Entity<ChangesPanel>,
    terminals: Entity<TerminalsStore>,
    settings: Entity<SettingsModal>,
    reflog: Entity<ReflogModal>,
    core: Arc<CoreState>,
    data_dir: PathBuf,
    open: bool,
    mode: PaletteMode,
    search_input: Entity<TextInput>,
    active: usize,
    last_query: String,
    last_mode: Option<PaletteMode>,
    branch_list: Option<Arc<cano_core::git::refs::BranchList>>,
    branches_loaded_for: Option<String>,
    /// Wired by RootView after construction.
    pub on_open_repo: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
    pub on_ask_prompt: Option<Rc<dyn Fn(PromptRequest, &mut Window, &mut App)>>,
    pub on_switch_workspace: Option<Rc<dyn Fn(String, &mut Window, &mut App)>>,
    pub on_open_repo_in_workspace: Option<Rc<dyn Fn(String, String, &mut Window, &mut App)>>,
    pub on_activate_repo_tab: Option<Rc<dyn Fn(usize, &mut Window, &mut App)>>,
}

impl CommandPalette {
    pub fn new(cx: &mut Context<Self>, deps: PaletteDeps) -> CommandPalette {
        let search_input = cx.new(|cx| TextInput::new(cx, "Type a command, repo, or setting…", String::new(), false));
        let obs = search_input.clone();
        cx.observe(&obs, |_, _, cx| cx.notify()).detach();
        CommandPalette {
            repos: deps.repos,
            ui: deps.ui,
            workspaces: deps.workspaces,
            feedback: deps.feedback,
            graph: deps.graph,
            changes: deps.changes,
            terminals: deps.terminals,
            settings: deps.settings,
            reflog: deps.reflog,
            core: deps.core,
            data_dir: deps.data_dir,
            open: false,
            mode: PaletteMode::Commands,
            search_input,
            active: 0,
            last_query: String::new(),
            last_mode: None,
            branch_list: None,
            branches_loaded_for: None,
            on_open_repo: None,
            on_ask_prompt: None,
            on_switch_workspace: None,
            on_open_repo_in_workspace: None,
            on_activate_repo_tab: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = true;
        self.mode = PaletteMode::Commands;
        self.active = 0;
        self.last_query.clear();
        self.last_mode = None;
        self.search_input
            .update(cx, |i, cx| i.set_value_programmatic(String::new(), cx));
        self.ensure_branches(cx);
        let handle = self.search_input.focus_handle(cx);
        window.focus(&handle, cx);
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.open = false;
        cx.notify();
    }

    fn ensure_branches(&mut self, cx: &mut Context<Self>) {
        let Some(repo) = self.repos.read(cx).active_path() else { return };
        if self.branches_loaded_for.as_deref() == Some(repo.as_str()) && self.branch_list.is_some() {
            // Refresh only when the store's refs have moved on (version bump).
            if !self.repos.read(cx).refs_stale() {
                return;
            }
        }
        self.branches_loaded_for = Some(repo.clone());
        let core = self.core.clone();
        let rx = runtime::core_task(async move {
            cano_core::git::refs::list_branches(&repo, &core.ref_caches).await
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(branches)) = rx.await {
                let _ = this.update(cx, |view, cx| {
                    view.branch_list = Some(Arc::new(branches));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn ops(&self, cx: &Context<Self>) -> OpDeps {
        OpDeps {
            feedback: self.feedback.clone(),
            repos: self.repos.clone(),
            graph: self.graph.clone(),
        }
    }

    fn ai_can_run(&self, cx: &App) -> bool {
        let Some(repo) = self.repos.read(cx).active_path() else {
            return false;
        };
        let cfg = cano_core::ai::get_config(&self.data_dir);
        let configured = cfg.provider != "none"
            && !(if cfg.provider == "openrouter" { &cfg.openrouter } else { &cfg.opencode_go })
                .token
                .trim()
                .is_empty();
        if !configured {
            return false;
        }
        let repos = self.repos.read(cx);
        let has_files = repos
            .tabs
            .iter()
            .find(|t| t.path == repo)
            .and_then(|t| t.status.clone())
            .is_some_and(|s| !s.files.is_empty());
        has_files && repos.graph.selected_hash.is_none() && self.changes.read(cx).stash_view_hash().is_none()
    }

    fn shortcut_text(&self, cx: &App, id: CustomShortcutId) -> Option<String> {
        let ui = self.ui.read(cx);
        let platform = ShortcutPlatform::current();
        let combo = shortcuts::effective_combo(&ui.shortcut_overrides, id, platform);
        let text = match platform {
            ShortcutPlatform::Mac => shortcuts::format_combo_mac(&combo),
            ShortcutPlatform::Win => shortcuts::format_combo(&combo),
        };
        Some(text.split('+').collect::<Vec<_>>().join(" "))
    }

    fn base_items(&self, cx: &App) -> Vec<PaletteItem> {
        let repos = self.repos.read(cx);
        let has_repo = repos.active_path().is_some();
        let ws = self.workspaces.read(cx);
        let multiple_ws = ws.names.len() > 1;
        let mut items: Vec<PaletteItem> = Vec::new();
        let mut push = |item: PaletteItem, items: &mut Vec<PaletteItem>| items.push(item);
        if has_repo {
            push(
                PaletteItem {
                    id: "pull".into(),
                    label: "Pull".into(),
                    description: "Bring remote changes into this branch".into(),
                    group: Some("Sync".into()),
                    icon: "lucide/arrow-down",
                    accent: None,
                    hint: None,
                    shortcut: self.shortcut_text(cx, CustomShortcutId::Pull),
                    current: false,
                    drill: false,
                    search_extra: String::new(),
                    action: PaletteAction::SyncPull,
                },
                &mut items,
            );
            push(
                PaletteItem {
                    id: "push".into(),
                    label: "Push".into(),
                    description: "Send local commits to the remote".into(),
                    group: Some("Sync".into()),
                    icon: "lucide/arrow-up",
                    accent: None,
                    hint: None,
                    shortcut: self.shortcut_text(cx, CustomShortcutId::Push),
                    current: false,
                    drill: false,
                    search_extra: String::new(),
                    action: PaletteAction::SyncPush,
                },
                &mut items,
            );
            push(
                PaletteItem {
                    id: "fetch".into(),
                    label: "Fetch".into(),
                    description: "Update remote branches and tags".into(),
                    group: Some("Sync".into()),
                    icon: "lucide/refresh-cw",
                    accent: None,
                    hint: None,
                    shortcut: self.shortcut_text(cx, CustomShortcutId::Fetch),
                    current: false,
                    drill: false,
                    search_extra: String::new(),
                    action: PaletteAction::SyncFetch,
                },
                &mut items,
            );
        }
        push(
            PaletteItem {
                id: "repo".into(),
                label: "Repo…".into(),
                description: if multiple_ws {
                    "Open a repository from any workspace".into()
                } else {
                    "Switch repository tab".into()
                },
                group: Some("Go to".into()),
                icon: "lucide/folder-git-2",
                accent: None,
                hint: None,
                shortcut: None,
                current: false,
                drill: true,
                search_extra: String::new(),
                action: PaletteAction::EnterMode(PaletteMode::Repo),
            },
            &mut items,
        );
        push(
            PaletteItem {
                id: "branch".into(),
                label: "Branch…".into(),
                description: "Checkout a local branch".into(),
                group: Some("Go to".into()),
                icon: "lucide/git-branch",
                accent: None,
                hint: None,
                shortcut: None,
                current: false,
                drill: true,
                search_extra: String::new(),
                action: PaletteAction::EnterMode(PaletteMode::Branch),
            },
            &mut items,
        );
        if multiple_ws {
            push(
                PaletteItem {
                    id: "workspace".into(),
                    label: "Workspace…".into(),
                    description: "Switch to another workspace".into(),
                    group: Some("Go to".into()),
                    icon: "lucide/layers",
                    accent: None,
                    hint: None,
                    shortcut: None,
                    current: false,
                    drill: true,
                    search_extra: String::new(),
                    action: PaletteAction::EnterMode(PaletteMode::Workspace),
                },
                &mut items,
            );
        }
        if has_repo {
            push(
                PaletteItem {
                    id: "openin".into(),
                    label: "Open in…".into(),
                    description: "Open this repository in an external app".into(),
                    group: Some("Go to".into()),
                    icon: "lucide/square-arrow-out-up-right",
                    accent: None,
                    hint: None,
                    shortcut: None,
                    current: false,
                    drill: true,
                    search_extra: String::new(),
                    action: PaletteAction::EnterMode(PaletteMode::OpenIn),
                },
                &mut items,
            );
        }
        if self.ai_can_run(cx) {
            push(
                PaletteItem {
                    id: "ai".into(),
                    label: "AI…".into(),
                    description: "Generate a commit message".into(),
                    group: Some("Actions".into()),
                    icon: "lucide/sparkles",
                    accent: None,
                    hint: None,
                    shortcut: None,
                    current: false,
                    drill: true,
                    search_extra: String::new(),
                    action: PaletteAction::EnterMode(PaletteMode::Ai),
                },
                &mut items,
            );
        }
        push(
            PaletteItem {
                id: "openRepo".into(),
                label: "Open repository".into(),
                description: "Pick a folder on disk".into(),
                group: Some("Actions".into()),
                icon: "lucide/folder",
                accent: None,
                hint: None,
                shortcut: self.shortcut_text(cx, CustomShortcutId::OpenRepo),
                current: false,
                drill: false,
                search_extra: String::new(),
                action: PaletteAction::OpenRepoPicker,
            },
            &mut items,
        );
        let has_files = repos
            .active_tab()
            .and_then(|t| t.status.clone())
            .is_some_and(|s| !s.files.is_empty());
        if has_files {
            push(
                PaletteItem {
                    id: "stash".into(),
                    label: "Stash changes".into(),
                    description: "Save uncommitted work to a new stash".into(),
                    group: Some("Actions".into()),
                    icon: "lucide/archive",
                    accent: None,
                    hint: None,
                    shortcut: None,
                    current: false,
                    drill: false,
                    search_extra: String::new(),
                    action: PaletteAction::CreateStash,
                },
                &mut items,
            );
        }
        if has_repo {
            push(
                PaletteItem {
                    id: "reflog".into(),
                    label: "Reflog".into(),
                    description: "Recover lost history".into(),
                    group: Some("Actions".into()),
                    icon: "lucide/history",
                    accent: None,
                    hint: None,
                    shortcut: None,
                    current: false,
                    drill: false,
                    search_extra: String::new(),
                    action: PaletteAction::OpenReflog,
                },
                &mut items,
            );
            push(
                PaletteItem {
                    id: "terminal".into(),
                    label: "Terminal".into(),
                    description: "Open, or show/hide this repo’s shells".into(),
                    group: Some("Actions".into()),
                    icon: "lucide/terminal",
                    accent: None,
                    hint: None,
                    shortcut: self.shortcut_text(cx, CustomShortcutId::Terminal),
                    current: false,
                    drill: false,
                    search_extra: String::new(),
                    action: PaletteAction::ToggleTerminal,
                },
                &mut items,
            );
            let mini = self.ui.read(cx).sidebar_mini;
            push(
                PaletteItem {
                    id: "sidebarMini".into(),
                    label: if mini { "Sidebar: expand".into() } else { "Sidebar: collapse to mini".into() },
                    description: if mini {
                        "Bring back the full sidebar".into()
                    } else {
                        "Shrink the sidebar to an icon rail".into()
                    },
                    group: Some("Actions".into()),
                    icon: if mini { "lucide/panel-left-open" } else { "lucide/panel-left-close" },
                    accent: None,
                    hint: None,
                    shortcut: Some("Ctrl B".into()),
                    current: false,
                    drill: false,
                    search_extra: String::new(),
                    action: PaletteAction::ToggleMiniSidebar,
                },
                &mut items,
            );
        }
        push(
            PaletteItem {
                id: "terminalKillAll".into(),
                label: "Terminal Kill All".into(),
                description: "End every shell of every repository".into(),
                group: Some("App".into()),
                icon: "lucide/trash-2",
                accent: None,
                hint: None,
                shortcut: None,
                current: false,
                drill: false,
                search_extra: String::new(),
                action: PaletteAction::KillAllTerminals,
            },
            &mut items,
        );
        push(
            PaletteItem {
                id: "settings".into(),
                label: "Settings".into(),
                description: SettingsTabKind::ALL.iter().map(|t| t.label()).collect::<Vec<_>>().join(", "),
                group: Some("App".into()),
                icon: "lucide/settings",
                accent: None,
                hint: None,
                shortcut: self.shortcut_text(cx, CustomShortcutId::Settings),
                current: false,
                drill: false,
                search_extra: String::new(),
                action: PaletteAction::OpenSettings(None),
            },
            &mut items,
        );
        items
    }

    fn repo_items(&self, cx: &App) -> Vec<PaletteItem> {
        let ws = self.workspaces.read(cx);
        let repos = self.repos.read(cx);
        let multi = ws.names.len() > 1;
        let active_path = repos.active_path();
        let mut out: Vec<PaletteItem> = Vec::new();
        // Current workspace first (live tabs), then other workspaces' sessions.
        let mut ordered_ws: Vec<String> = vec![ws.active.clone()];
        for name in &ws.names {
            if *name != ws.active {
                ordered_ws.push(name.clone());
            }
        }
        for ws_name in &ordered_ws {
            let is_current_ws = *ws_name == ws.active;
            let session = ws.session(ws_name).cloned().unwrap_or_default();
            let paths: Vec<String> = if is_current_ws {
                repos.tabs.iter().map(|t| t.path.clone()).collect()
            } else {
                session.paths.clone()
            };
            for path in &paths {
                let name = std::path::Path::new(path)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.clone());
                let is_active_tab = is_current_ws && active_path.as_deref() == Some(path.as_str());
                let tab_index = if is_current_ws {
                    repos.tabs.iter().position(|t| &t.path == path)
                } else {
                    None
                };
                out.push(PaletteItem {
                    id: format!("{ws_name}\u{0}{path}"),
                    label: name,
                    description: path.clone(),
                    group: None,
                    icon: "lucide/folder-git-2",
                    accent: None,
                    hint: if multi { Some(ws_name.clone()) } else { None },
                    shortcut: None,
                    current: is_active_tab,
                    drill: false,
                    search_extra: if multi {
                        format!("{path} {ws_name}")
                    } else {
                        path.clone()
                    },
                    action: if is_current_ws {
                        match tab_index {
                            Some(idx) => PaletteAction::ActivateRepoTab(idx),
                            None => PaletteAction::Noop,
                        }
                    } else {
                        PaletteAction::OpenRepoInWorkspace(ws_name.clone(), path.clone())
                    },
                });
            }
        }
        out
    }

    fn branch_items(&self, cx: &App) -> Vec<PaletteItem> {
        let Some(list) = &self.branch_list else {
            return Vec::new();
        };
        let mut locals: Vec<&cano_core::git::refs::BranchInfo> =
            list.local.iter().filter(|b| b.detached != Some(true)).collect();
        locals.sort_by_key(|b| !b.current);
        locals
            .into_iter()
            .map(|branch| {
                let mut desc_parts: Vec<String> = Vec::new();
                if let Some(hash) = &branch.commit_hash {
                    desc_parts.push(hash.chars().take(7).collect::<String>());
                }
                if let Some(a) = branch.ahead {
                    if a > 0 {
                        desc_parts.push(format!("↑{a}"));
                    }
                }
                if let Some(b) = branch.behind {
                    if b > 0 {
                        desc_parts.push(format!("↓{b}"));
                    }
                }
                PaletteItem {
                    id: branch.name.clone(),
                    label: branch.name.clone(),
                    description: desc_parts.join(" · "),
                    group: None,
                    icon: "lucide/git-branch",
                    accent: None,
                    hint: None,
                    shortcut: None,
                    current: branch.current,
                    drill: false,
                    search_extra: String::new(),
                    action: PaletteAction::CheckoutBranch(branch.name.clone()),
                }
            })
            .collect()
    }

    fn workspace_items(&self, cx: &App) -> Vec<PaletteItem> {
        let ws = self.workspaces.read(cx);
        ws.names
            .iter()
            .map(|name| PaletteItem {
                id: name.clone(),
                label: name.clone(),
                description: String::new(),
                group: None,
                icon: "lucide/layers",
                accent: None,
                hint: None,
                shortcut: None,
                current: *name == ws.active,
                drill: false,
                search_extra: String::new(),
                action: PaletteAction::SwitchWorkspace(name.clone()),
            })
            .collect()
    }

    fn ai_items(&self, theme: &Theme) -> Vec<PaletteItem> {
        vec![
            PaletteItem {
                id: "aiGenerate".into(),
                label: "AI: Generate message".into(),
                description: "Fill in the message only".into(),
                group: None,
                icon: "lucide/sparkles",
                accent: Some(theme.green),
                hint: None,
                shortcut: None,
                current: false,
                drill: false,
                search_extra: String::new(),
                action: PaletteAction::AiRun("off"),
            },
            PaletteItem {
                id: "aiGenerateCommit".into(),
                label: "AI: Generate message & commit".into(),
                description: "Then commit right away".into(),
                group: None,
                icon: "lucide/sparkles",
                accent: Some(theme.orange),
                hint: None,
                shortcut: None,
                current: false,
                drill: false,
                search_extra: String::new(),
                action: PaletteAction::AiRun("commit"),
            },
            PaletteItem {
                id: "aiGenerateCommitPush".into(),
                label: "AI: Generate message & commit & push".into(),
                description: "Then commit and push to the remote".into(),
                group: None,
                icon: "lucide/sparkles",
                accent: Some(theme.red),
                hint: None,
                shortcut: None,
                current: false,
                drill: false,
                search_extra: String::new(),
                action: PaletteAction::AiRun("commit-push"),
            },
        ]
    }

    fn openin_items(&self, cx: &App) -> Vec<PaletteItem> {
        let Some(repo) = self.repos.read(cx).active_path() else {
            return Vec::new();
        };
        let targets = cano_core::open_in::open_in_targets(&repo);
        let mut items = vec![
            PaletteItem {
                id: "openin-folder".into(),
                label: "Open in: Folder".into(),
                description: String::new(),
                group: None,
                icon: "lucide/folder",
                accent: None,
                hint: None,
                shortcut: None,
                current: false,
                drill: false,
                search_extra: String::new(),
                action: PaletteAction::OpenIn("folder"),
            },
            PaletteItem {
                id: "openin-terminal".into(),
                label: "Open in: Terminal".into(),
                description: String::new(),
                group: None,
                icon: "lucide/terminal",
                accent: None,
                hint: None,
                shortcut: None,
                current: false,
                drill: false,
                search_extra: String::new(),
                action: PaletteAction::OpenIn("terminal"),
            },
            PaletteItem {
                id: "openin-vscode".into(),
                label: "Open in: VS Code".into(),
                description: String::new(),
                group: None,
                icon: "devicon/vscode",
                accent: None,
                hint: None,
                shortcut: None,
                current: false,
                drill: false,
                search_extra: String::new(),
                action: PaletteAction::OpenIn("vscode"),
            },
        ];
        if targets.kiro.is_some() {
            items.push(PaletteItem {
                id: "openin-kiro".into(),
                label: "Open in: Kiro".into(),
                description: String::new(),
                group: None,
                icon: "thesvg-color/kiro",
                accent: None,
                hint: None,
                shortcut: None,
                current: false,
                drill: false,
                search_extra: String::new(),
                action: PaletteAction::OpenIn("kiro"),
            });
        }
        if targets.visual_studio.is_some() {
            items.push(PaletteItem {
                id: "openin-visualstudio".into(),
                label: "Open in: Visual Studio".into(),
                description: String::new(),
                group: None,
                icon: "devicon/visualstudio",
                accent: None,
                hint: None,
                shortcut: None,
                current: false,
                drill: false,
                search_extra: String::new(),
                action: PaletteAction::OpenIn("visualstudio"),
            });
        }
        if targets.rider.is_some() {
            items.push(PaletteItem {
                id: "openin-rider".into(),
                label: "Open in: Rider".into(),
                description: String::new(),
                group: None,
                icon: "devicon/rider",
                accent: None,
                hint: None,
                shortcut: None,
                current: false,
                drill: false,
                search_extra: String::new(),
                action: PaletteAction::OpenIn("rider"),
            });
        }
        items
    }

    fn settings_items(&self, theme: &Theme) -> Vec<PaletteItem> {
        SettingsTabKind::ALL
            .iter()
            .map(|tab| PaletteItem {
                id: format!("settings:{}", tab.label().to_lowercase()),
                label: tab.label().to_string(),
                description: "Settings tab".to_string(),
                group: None,
                icon: match tab {
                    SettingsTabKind::Appearance => "lucide/palette",
                    SettingsTabKind::General => "lucide/sliders-horizontal",
                    SettingsTabKind::Remotes => "lucide/globe2",
                    SettingsTabKind::Ai => "lucide/sparkles",
                    SettingsTabKind::Terminal => "lucide/terminal",
                    SettingsTabKind::Shortcuts => "lucide/keyboard",
                },
                accent: None,
                hint: None,
                shortcut: None,
                current: false,
                drill: false,
                search_extra: "settings".to_string(),
                action: PaletteAction::OpenSettings(Some(*tab)),
            })
            .collect::<Vec<_>>()
    }

    /// (sections, flat items) for the current mode + query.
    fn sections(&self, cx: &App, theme: &Theme) -> (Vec<(Option<String>, Vec<PaletteItem>)>, Vec<PaletteItem>) {
        let query = self.search_input.read(cx).value().trim().to_string();
        let searching = !query.is_empty();
        let match_item = |item: &PaletteItem| item.matches(&query);
        if self.mode != PaletteMode::Commands {
            let source = match self.mode {
                PaletteMode::Repo => self.repo_items(cx),
                PaletteMode::Branch => self.branch_items(cx),
                PaletteMode::Workspace => self.workspace_items(cx),
                PaletteMode::Ai => self.ai_items(theme),
                PaletteMode::OpenIn => self.openin_items(cx),
                PaletteMode::Commands => unreachable!(),
            };
            let filtered: Vec<PaletteItem> = source.into_iter().filter(|i| match_item(i)).collect();
            let flat = filtered.clone();
            return (vec![(None, filtered)], flat);
        }
        let base = self.base_items(cx);
        if !searching {
            let mut sections: Vec<(Option<String>, Vec<PaletteItem>)> = Vec::new();
            for title in ["Sync", "Go to", "Actions", "App"] {
                let items: Vec<PaletteItem> = base.iter().filter(|i| i.group.as_deref() == Some(title)).cloned().collect();
                if !items.is_empty() {
                    sections.push((Some(title.to_string()), items));
                }
            }
            let flat: Vec<PaletteItem> = sections.iter().flat_map(|(_, items)| items.iter().cloned()).collect();
            return (sections, flat);
        }
        let cap = 8usize;
        let mut sections: Vec<(Option<String>, Vec<PaletteItem>)> = Vec::new();
        let mut add = |title: &str, items: Vec<PaletteItem>, sections: &mut Vec<(Option<String>, Vec<PaletteItem>)>| {
            if !items.is_empty() {
                sections.push((Some(title.to_string()), items));
            }
        };
        add("Commands", base.into_iter().filter(|i| match_item(i)).collect(), &mut sections);
        if self.repos.read(cx).active_path().is_some() {
            add("Open in", self.openin_items(cx).into_iter().filter(|i| match_item(i)).collect(), &mut sections);
        }
        add(
            "Repositories",
            self.repo_items(cx).into_iter().filter(|i| match_item(i)).take(cap).collect(),
            &mut sections,
        );
        add(
            "Branches",
            self.branch_items(cx).into_iter().filter(|i| match_item(i)).take(cap).collect(),
            &mut sections,
        );
        if self.workspaces.read(cx).names.len() > 1 {
            add("Workspaces", self.workspace_items(cx).into_iter().filter(|i| match_item(i)).collect(), &mut sections);
        }
        if self.ai_can_run(cx) {
            add("AI", self.ai_items(theme).into_iter().filter(|i| match_item(i)).collect(), &mut sections);
        }
        add("Settings", self.settings_items(theme).into_iter().filter(|i| match_item(i)).collect(), &mut sections);
        let flat: Vec<PaletteItem> = sections.iter().flat_map(|(_, items)| items.iter().cloned()).collect();
        (sections, flat)
    }

    fn run_action(&mut self, cx: &mut Context<Self>, window: &mut Window, action: &PaletteAction) {
        match action {
            PaletteAction::Noop => {
                self.close(cx);
            }
            PaletteAction::EnterMode(mode) => {
                self.mode = *mode;
                self.active = 0;
                self.search_input.update(cx, |i, cx| i.set_value_programmatic(String::new(), cx));
                if *mode == PaletteMode::Branch {
                    self.ensure_branches(cx);
                }
                cx.notify();
            }
            PaletteAction::SyncFetch | PaletteAction::SyncPull | PaletteAction::SyncPush => {
                let Some(repo) = self.repos.read(cx).active_path() else {
                    self.close(cx);
                    return;
                };
                if self.feedback.read(cx).busy {
                    return;
                }
                let auth = cano_core::auth::auth_git_env(&self.data_dir.clone());
                let ops = self.ops(cx);
                let task_repo = repo.clone();
                let (done, kind, fut): (&str, ToastKind, std::pin::Pin<Box<dyn std::future::Future<Output = Result<bool, String>> + Send>>) =
                    match action {
                        PaletteAction::SyncFetch => (
                            "Fetched",
                            ToastKind::Fetch,
                            Box::pin(async move {
                                cano_core::git::remotes::fetch_all(&task_repo, &auth).await.map(|_| false)
                            }),
                        ),
                        PaletteAction::SyncPull => (
                            "Pulled",
                            ToastKind::Pull,
                            Box::pin(async move {
                                cano_core::git::remotes::pull(&task_repo, false, &auth).await.map(|_| false)
                            }),
                        ),
                        _ => (
                            "Pushed",
                            ToastKind::Push,
                            Box::pin(async move {
                                cano_core::git::remotes::push(&task_repo, false, &auth).await.map(|_| false)
                            }),
                        ),
                    };
                self.close(cx);
                let done = done.to_string();
                ops::run_git_op(cx, &ops, repo, done, kind, false, fut);
            }
            PaletteAction::OpenRepoPicker => {
                self.close(cx);
                if let Some(cb) = &self.on_open_repo {
                    cb(window, cx);
                }
            }
            PaletteAction::CreateStash => {
                let Some(repo) = self.repos.read(cx).active_path() else {
                    self.close(cx);
                    return;
                };
                self.close(cx);
                if let Some(cb) = &self.on_ask_prompt {
                    cb(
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
            }
            PaletteAction::OpenReflog => {
                self.close(cx);
                let reflog = self.reflog.clone();
                reflog.update(cx, |m, cx| m.open(window, cx));
            }
            PaletteAction::ToggleTerminal => {
                let Some(repo) = self.repos.read(cx).active_path() else {
                    self.close(cx);
                    return;
                };
                self.close(cx);
                let terminals = self.terminals.clone();
                terminals.update(cx, |store, cx| store.toggle(cx, window, &repo));
            }
            PaletteAction::ToggleMiniSidebar => {
                self.close(cx);
                self.ui.update(cx, |ui, _| {
                    ui.sidebar_mini = !ui.sidebar_mini;
                    ui.save();
                });
                cx.notify();
            }
            PaletteAction::KillAllTerminals => {
                self.close(cx);
                self.feedback.update(cx, |fb, cx| {
                    fb.ask_confirm(
                        "End every terminal shell in every repository?",
                        "Kill all",
                        ConfirmAction::KillAllTerminals,
                    );
                    cx.notify();
                });
                cx.notify();
            }
            PaletteAction::OpenSettings(tab) => {
                let tab = *tab;
                self.close(cx);
                let settings = self.settings.clone();
                settings.update(cx, |m, cx| m.open(tab, window, cx));
            }
            PaletteAction::AiRun(mode) => {
                let mode = *mode;
                self.close(cx);
                let changes = self.changes.clone();
                changes.update(cx, |panel, cx| panel.run_ai_mode(cx, mode));
            }
            PaletteAction::CheckoutBranch(name) => {
                let Some(repo) = self.repos.read(cx).active_path() else {
                    self.close(cx);
                    return;
                };
                let current = self
                    .repos
                    .read(cx)
                    .active_tab()
                    .map(|t| t.branch.clone())
                    .unwrap_or_default();
                self.close(cx);
                if name == &current {
                    return;
                }
                let ops = self.ops(cx);
                let ui = self.ui.clone();
                ops::checkout_flow(cx, &ops, &ui, repo, name.clone(), false, name.clone());
            }
            PaletteAction::ActivateRepoTab(idx) => {
                let idx = *idx;
                self.close(cx);
                if let Some(cb) = &self.on_activate_repo_tab {
                    cb(idx, window, cx);
                } else {
                    self.repos.update(cx, |repos, _| repos.select_tab(idx));
                    let graph = self.graph.clone();
                    graph.update(cx, |g, cx| g.ensure_log_loaded(cx));
                    cx.notify();
                }
            }
            PaletteAction::SwitchWorkspace(name) => {
                let name = name.clone();
                self.close(cx);
                if let Some(cb) = &self.on_switch_workspace {
                    cb(name, window, cx);
                }
            }
            PaletteAction::OpenRepoInWorkspace(ws_name, path) => {
                let ws_name = ws_name.clone();
                let path = path.clone();
                self.close(cx);
                if let Some(cb) = &self.on_open_repo_in_workspace {
                    cb(ws_name, path, window, cx);
                }
            }
            PaletteAction::OpenIn(kind) => {
                let Some(repo) = self.repos.read(cx).active_path() else {
                    self.close(cx);
                    return;
                };
                self.close(cx);
                let kind = *kind;
                let result = match kind {
                    "folder" => crate::views::diff::os_open(std::path::Path::new(&repo)),
                    "terminal" => cano_core::open_in::open_terminal(&repo),
                    "vscode" => cano_core::open_in::open_vscode(&repo, &repo),
                    "kiro" => cano_core::open_in::open_kiro(&repo, &repo),
                    "visualstudio" => cano_core::open_in::open_visual_studio(&repo),
                    "rider" => cano_core::open_in::open_rider(&repo, &repo),
                    _ => Ok(()),
                };
                if let Err(e) = result {
                    self.feedback.update(cx, |fb, cx| {
                        fb.notify_error(e);
                        cx.notify();
                    });
                }
                cx.notify();
            }
        }
    }

    fn on_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        match key {
            "escape" => {
                cx.stop_propagation();
                if self.mode != PaletteMode::Commands {
                    self.mode = PaletteMode::Commands;
                    self.search_input.update(cx, |i, cx| i.set_value_programmatic(String::new(), cx));
                    self.active = 0;
                    cx.notify();
                } else {
                    self.close(cx);
                }
            }
            "tab" => {
                cx.stop_propagation();
                self.close(cx);
            }
            "down" | "up" | "home" | "end" => {
                let theme = theme::active(cx);
                let (_, flat) = self.sections(cx, &theme);
                if flat.is_empty() {
                    return;
                }
                cx.stop_propagation();
                let len = flat.len() as i64;
                self.active = match key {
                    "down" => ((self.active as i64 + 1) % len) as usize,
                    "up" => ((self.active as i64 - 1).rem_euclid(len)) as usize,
                    "home" => 0,
                    _ => (len - 1) as usize,
                };
                cx.notify();
            }
            "enter" => {
                let theme = theme::active(cx);
                let (_, flat) = self.sections(cx, &theme);
                if let Some(item) = flat.get(self.active).cloned() {
                    cx.stop_propagation();
                    self.run_action(cx, window, &item.action);
                }
            }
            _ => {}
        }
    }
}

fn split_label(label: &str, query: &str) -> (String, String, String) {
    let q = query.trim();
    if q.is_empty() {
        return (label.to_string(), String::new(), String::new());
    }
    let lower_label = label.to_lowercase();
    let lower_q = q.to_lowercase();
    match lower_label.find(&lower_q) {
        Some(start) => {
            let before = label[..start].to_string();
            let matched = label[start..start + q.len()].to_string();
            let after = label[start + q.len()..].to_string();
            (before, matched, after)
        }
        None => (label.to_string(), String::new(), String::new()),
    }
}

impl Render for CommandPalette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            return div().into_any_element();
        }
        let theme = theme::active(cx);
        let ui = self.ui.read(cx).clone();
        let scale = (ui.font_size as f32 / 14.0) * (ui.zoom as f32 / 100.0);
        let query = self.search_input.read(cx).value().trim().to_string();
        if query != self.last_query || self.last_mode != Some(self.mode) {
            self.last_query = query.clone();
            self.last_mode = Some(self.mode);
            self.active = 0;
            let ph = self.mode.placeholder(self.workspaces.read(cx).names.len() > 1);
            self.search_input.update(cx, |i, _| i.set_placeholder(ph));
        }
        let (sections, flat) = self.sections(cx, &theme);
        if self.active >= flat.len() {
            self.active = 0;
        }
        let active_item = flat.get(self.active).cloned();

        let multiple_ws = self.workspaces.read(cx).names.len() > 1;
        // Field row: back chip in drill modes, the search input, muted context.
        let mut field_row = div().w_full().h_full().flex().items_center().gap_2();
        if let Some(chip) = self.mode.chip_label() {
            field_row = field_row.child(
                div()
                    .id("palette-back")
                    .flex()
                    .items_center()
                    .gap_1()
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded_full()
                    .bg(theme.surface_2)
                    .border_1()
                    .border_color(theme.line)
                    .cursor_pointer()
                    .flex_none()
                    .text_size(px(11.0 * scale))
                    .text_color(theme.teal)
                    .on_click(cx.listener(|view, _ev: &ClickEvent, _w, cx| {
                        view.mode = PaletteMode::Commands;
                        view.search_input.update(cx, |i, cx| i.set_value_programmatic(String::new(), cx));
                        view.active = 0;
                        cx.notify();
                    }))
                    .child("‹ ".to_string())
                    .child(chip.to_string()),
            );
        }
        field_row = field_row.child(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .items_center()
                .child(self.search_input.clone()),
        );
        let context_text = {
            let repos = self.repos.read(cx);
            repos.active_tab().map(|t| {
                let branch = &t.branch;
                if branch.is_empty() || branch == "HEAD (detached)" {
                    t.name.clone()
                } else {
                    format!("{} · {}", t.name, branch)
                }
            })
        };
        if let Some(context) = context_text {
            field_row = field_row.child(
                div()
                    .flex_none()
                    .text_size(px(11.0 * scale))
                    .text_color(theme.text_muted)
                    .child(context),
            );
        }

        let mut list = div()
            .id("palette-list")
            .flex()
            .flex_col()
            .gap(px(1.0))
            .max_h(px(360.0))
            .overflow_y_scroll();
        let mut flat_idx = 0usize;
        for (section_idx, (title, items)) in sections.iter().enumerate() {
            if let Some(title) = title {
                if section_idx > 0 {
                    list = list.child(div().mx(px(10.0)).my(px(4.0)).h(px(1.0)).bg(theme.line_soft));
                }
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px(px(10.0))
                        .py(px(4.0))
                        .child(
                            div()
                                .px(px(8.0))
                                .py(px(1.0))
                                .rounded_full()
                                .bg(theme::tint(theme.teal, 0.14))
                                .text_size(px(10.0 * scale))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.teal)
                                .child(title.clone()),
                        ),
                );
            }
            for item in items {
                let idx = flat_idx;
                flat_idx += 1;
                let is_active = idx == self.active;
                let (before, matched, after) = split_label(&item.label, &query);
                let mut label_row = div().flex().items_center().gap_1().min_w_0();
                if !before.is_empty() {
                    label_row = label_row.child(div().child(before));
                }
                if !matched.is_empty() {
                    label_row = label_row.child(div().text_color(theme.green).child(matched));
                }
                if !after.is_empty() {
                    label_row = label_row.child(div().child(after));
                }
                let icon_color = item.accent.unwrap_or(theme.text_muted);
                let action = item.action.clone();
                list = list.child(
                    div()
                        .id(SharedString::from(format!("palette-item-{idx}")))
                        .h(px(32.0))
                        .px(px(10.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .gap_2()
                        .cursor_pointer()
                        .bg(if is_active {
                            theme::with_alpha(theme.surface_selected, 0.7)
                        } else {
                            theme::hsla(0)
                        })
                        .hover(move |style| style.bg(theme.surface_hover))
                        .text_size(px(13.0 * scale))
                        .text_color(theme.text_secondary)
                        .on_click(cx.listener(move |view, _ev: &ClickEvent, window, cx| {
                            if view.active == idx {
                                view.run_action(cx, window, &action);
                            } else {
                                view.active = idx;
                                cx.notify();
                            }
                        }))
                        .child(icon(item.icon, 15.0, icon_color))
                        .child(label_row)
                        .child(div().flex_1())
                        .child(if item.current {
                            div()
                                .text_size(px(11.0 * scale))
                                .text_color(theme.green)
                                .flex_none()
                                .child("current".to_string())
                                .into_any_element()
                        } else if let Some(hint) = &item.hint {
                            div()
                                .text_size(px(11.0 * scale))
                                .text_color(theme.text_muted)
                                .flex_none()
                                .child(hint.clone())
                                .into_any_element()
                        } else if let Some(shortcut) = &item.shortcut {
                            div()
                                .text_size(px(11.0 * scale))
                                .text_color(theme.text_muted)
                                .flex_none()
                                .child(shortcut.clone())
                                .into_any_element()
                        } else if item.drill {
                            icon("lucide/chevron-right", 14.0, theme.text_muted).into_any_element()
                        } else {
                            div().into_any_element()
                        }),
                );
            }
        }
        if flat.is_empty() {
            list = list.child(
                div()
                    .px(px(12.0))
                    .py(px(10.0))
                    .text_size(px(12.0 * scale))
                    .text_color(theme.text_muted)
                    .child(self.mode.empty_text().to_string()),
            );
        }

        let detail = active_item.as_ref().map(|item| {
            let verb = if item.drill { "↵ open" } else { "↵ run" };
            div()
                .flex()
                .items_center()
                .gap_2()
                .px(px(12.0))
                .py(px(7.0))
                .border_t_1()
                .border_color(theme.line_soft)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(11.0 * scale))
                        .text_color(theme.text_muted)
                        .child(item.description.clone()),
                )
                .child(
                    div()
                        .text_size(px(11.0 * scale))
                        .text_color(theme.text_muted)
                        .flex_none()
                        .child(verb.to_string()),
                )
        });

        let card = div()
            .id("palette-card")
            .w(px(640.0f32.min((window.bounds().size.width.as_f32() - 32.0).max(320.0))))
            .flex()
            .flex_col()
            .rounded(px(16.0))
            .border_1()
            .border_color(theme.line)
            .bg(theme.surface_1)
            .font(theme.ui_font())
            .text_size(px(13.0 * scale))
            .text_color(theme.text)
            .p(px(8.0))
            .child(
                div()
                    .h(px(38.0))
                    .px(px(8.0))
                    .rounded_full()
                    .bg(theme.surface_2)
                    .border_1()
                    .border_color(theme.line)
                    .flex()
                    .items_center()
                    .child(field_row),
            )
            .child(list)
            .children(detail);

        div()
            .id("palette-overlay")
            .absolute()
            .left_0()
            .top_0()
            .right_0()
            .bottom_0()
            .bg(theme::with_alpha(theme.canvas, 0.5))
            .flex()
            .items_start()
            .justify_center()
            .pt(px(72.0))
            .on_key_down(cx.listener(Self::on_key_down))
            .child(card)
            .into_any_element()
    }
}
