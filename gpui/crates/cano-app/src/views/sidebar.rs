//! Sidebar (`Sidebar.vue` + `StashPanel.vue` bottom half + `SidebarRail.vue`): toolbar with
//! brand/search/collapse-all, LOCAL/REMOTE/TAGS/STASHES flat sections (windowed lists like the
//! Vue `useListWindow`), section collapse persisted in `ui.sidebarSections`, pinned section
//! heights honoured (drag resizers deferred with the other splitters), bottom zoom/version/
//! settings row, and the mini rail with hover-peek/keyboard-pinned panel (Ctrl+B).
//!
//! Row actions mirror the Vue flows: click locates in the graph, double-click checks out,
//! right-click opens the per-feature context menu, solo dims the other branches.

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{
    App, Context, Div, Entity, FocusHandle, Hsla, IntoElement, KeyDownEvent, MouseButton,
    MouseMoveEvent, Render, ScrollStrategy, SharedString, Stateful, UniformListScrollHandle,
    Window, deferred, div, img, px, uniform_list,
};

use cano_core::git::refs::{BranchInfo, BranchList, StashEntry, TagRef};

use crate::graph::format::format_date_pattern;
use crate::state::feedback::{ConfirmAction, Feedback, PromptAction, PromptRequest, ToastKind};
use crate::state::repo::RepoStore;
use crate::state::ui::UiSettings;
use crate::state::updater::UpdateStatus;
use crate::theme::{self, Theme};
use crate::ui::icon::{LOGO_PATH, icon};
use crate::ui::menu::{ContextMenu, MenuEntry, MenuHeader, MenuItem, MenuState, MenuTone};
use crate::ui::text_input::TextInput;
use crate::views::changes::ChangesPanel;
use crate::views::graph::GraphView;
use crate::views::ops::{self, OpDeps};

pub struct SidebarDeps {
    pub repos: Entity<RepoStore>,
    pub ui: Entity<UiSettings>,
    pub feedback: Entity<Feedback>,
    pub data_dir: std::path::PathBuf,
    pub graph: Entity<GraphView>,
    pub changes: Entity<ChangesPanel>,
    pub menu: Entity<ContextMenu>,
    pub rebase: Entity<crate::views::rebase::RebaseEditor>,
    pub updater: Entity<crate::state::updater::UpdaterStore>,
}

const LOCAL: usize = 0;
const REMOTE: usize = 1;
const TAGS: usize = 2;
const STASHES: usize = 3;
const SECTION_KEYS: [&str; 4] = ["local", "remote", "tags", "stashes"];
const SECTION_TITLES: [&str; 4] = ["LOCAL BRANCHES", "REMOTE BRANCHES", "TAGS", "STASHES"];

pub struct SidebarView {
    repos: Entity<RepoStore>,
    ui: Entity<UiSettings>,
    feedback: Entity<Feedback>,
    data_dir: std::path::PathBuf,
    graph: Entity<GraphView>,
    changes: Entity<ChangesPanel>,
    menu: Entity<ContextMenu>,
    rebase: Entity<crate::views::rebase::RebaseEditor>,
    updater: Entity<crate::state::updater::UpdaterStore>,
    search_input: Entity<TextInput>,
    focus_handles: [FocusHandle; 4],
    scrolls: [UniformListScrollHandle; 4],
    focus_idx: [Option<usize>; 4],
    last_click: Option<(usize, usize, Instant)>,
    peek_open: bool,
    peek_pinned: bool,
    peek_focus_pending: bool,
    peek_section: usize,
    hover_seq: u64,
    /// Wired by RootView after construction (opens the Settings placeholder until Phase 7).
    pub on_settings: Option<Rc<dyn Fn(crate::state::feedback::SettingsTabKind, &mut Window, &mut App)>>,
}

impl SidebarView {
    pub fn new(cx: &mut Context<Self>, deps: SidebarDeps) -> SidebarView {
        let search_input = cx.new(|cx| TextInput::new(cx, "Search…", String::new(), false));
        let repos = deps.repos.clone();
        cx.observe(&repos, |view, _, cx| {
            view.ensure_refs(cx);
            cx.notify();
        })
        .detach();
        let search_obs = search_input.clone();
        cx.observe(&search_obs, |_, _, cx| cx.notify()).detach();
        SidebarView {
            repos: deps.repos,
            ui: deps.ui,
            feedback: deps.feedback,
            data_dir: deps.data_dir,
            graph: deps.graph,
            changes: deps.changes,
            menu: deps.menu,
            rebase: deps.rebase,
            updater: deps.updater,
            search_input,
            focus_handles: [
                cx.focus_handle(),
                cx.focus_handle(),
                cx.focus_handle(),
                cx.focus_handle(),
            ],
            scrolls: [
                UniformListScrollHandle::default(),
                UniformListScrollHandle::default(),
                UniformListScrollHandle::default(),
                UniformListScrollHandle::default(),
            ],
            focus_idx: [None; 4],
            last_click: None,
            peek_open: false,
            peek_pinned: false,
            peek_focus_pending: false,
            peek_section: LOCAL,
            hover_seq: 0,
            on_settings: None,
        }
    }

    fn ops(&self) -> OpDeps {
        OpDeps {
            feedback: self.feedback.clone(),
            repos: self.repos.clone(),
            graph: self.graph.clone(),
        }
    }

    fn ensure_refs(&self, cx: &mut Context<Self>) {
        if self.repos.read(cx).refs_stale() {
            let auth = cano_core::auth::auth_git_env(&self.data_dir);
            self.repos.update(cx, |repos, cx| repos.ensure_refs(cx, auth));
        }
    }

    fn active_repo(&self, cx: &Context<Self>) -> Option<String> {
        self.repos.read(cx).active_path()
    }

    fn current_branch(&self, cx: &Context<Self>) -> String {
        self.repos
            .read(cx)
            .active_tab()
            .map(|t| t.branch.clone())
            .unwrap_or_default()
    }

    /// Escape routing from RootView: close the peek panel. Returns true when handled.
    pub fn close_peek(&mut self, cx: &mut Context<Self>) -> bool {
        if self.peek_open {
            self.peek_open = false;
            self.peek_pinned = false;
            self.peek_focus_pending = false;
            cx.notify();
            true
        } else {
            false
        }
    }

    fn open_peek(&mut self, section: usize, pinned: bool, cx: &mut Context<Self>) {
        self.peek_section = section;
        self.peek_pinned = pinned;
        self.peek_open = true;
        self.peek_focus_pending = true;
        // Expand the pinned section like Vue's focusSection does.
        self.set_section_expanded(section, true, cx);
        cx.notify();
    }

    fn set_section_expanded(&self, section: usize, value: bool, cx: &mut Context<Self>) {
        self.ui.update(cx, |ui, _| {
            match section {
                LOCAL => ui.sidebar_sections.local = value,
                REMOTE => ui.sidebar_sections.remote = value,
                TAGS => ui.sidebar_sections.tags = value,
                _ => ui.sidebar_sections.stashes = value,
            }
            ui.save();
        });
    }

    fn section_expanded(&self, cx: &Context<Self>, section: usize) -> bool {
        let ui = self.ui.read(cx);
        match section {
            LOCAL => ui.sidebar_sections.local,
            REMOTE => ui.sidebar_sections.remote,
            TAGS => ui.sidebar_sections.tags,
            _ => ui.sidebar_sections.stashes,
        }
    }

    fn toggle_all_sections(&mut self, cx: &mut Context<Self>) {
        let any_collapsed = (0..4).any(|s| !self.section_expanded(cx, s));
        let target = any_collapsed;
        self.ui.update(cx, |ui, _| {
            ui.sidebar_sections.local = target;
            ui.sidebar_sections.remote = target;
            ui.sidebar_sections.tags = target;
            ui.sidebar_sections.stashes = target;
            ui.save();
        });
        cx.notify();
    }

    fn toast(&self, cx: &mut Context<Self>, message: impl Into<String>, kind: ToastKind) {
        self.feedback
            .update(cx, |feedback, _| feedback.notify(message.into(), Some(kind)));
        cx.notify();
    }

    fn copy_text(&self, cx: &mut Context<Self>, text: &str, done: &str) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.to_string()));
        self.toast(cx, done.to_string(), ToastKind::Success);
    }

    /// Click-to-locate (Sidebar.vue `focusBranch`/`focusTag`): reveals the commit in the
    /// graph when it is on a loaded page, warns otherwise (BlameModal's rule).
    pub fn locate_hash(&self, cx: &mut Context<Self>, hash: &str) {
        let graph = self.graph.clone();
        let feedback = self.feedback.clone();
        let hash_owned = hash.to_string();
        graph.update(cx, |graph, cx| {
            if !graph.reveal_commit(&hash_owned, cx) {
                feedback.update(cx, |feedback, cx| {
                    feedback.notify(
                        "That commit is not on the graph's loaded pages yet",
                        Some(ToastKind::Warning),
                    );
                    cx.notify();
                });
            }
        });
    }

    fn hash_for_branch(&self, cx: &Context<Self>, branch: &BranchInfo, remote: bool) -> Option<String> {
        if let Some(hash) = &branch.commit_hash {
            return Some(hash.clone());
        }
        let repos = self.repos.read(cx);
        repos.graph.commits.iter().find(|c| {
            // refs come from %d decoration: "main", "HEAD -> main", "remote:origin/main", "tag: v1"
            c.refs.iter().any(|r| {
                r == &branch.name
                    || r == &format!("HEAD -> {}", branch.name)
                    || r == &format!("remote:{}", branch.name)
            })
        }).map(|c| c.hash.clone()).or_else(|| {
            let _ = remote;
            None
        })
    }

    fn solo_active(&self, cx: &Context<Self>) -> Option<String> {
        self.repos.read(cx).graph.solo_branch.clone()
    }

    fn solo_guard(&self, cx: &mut Context<Self>, name: &str) -> bool {
        // Vue silently ignores checkout/delete while another branch is soloed.
        matches!(self.solo_active(cx), Some(solo) if solo != name)
    }

    pub fn toggle_solo(&self, cx: &mut Context<Self>, name: &str) {
        // Empty name = the row's solo-exit (clear solo).
        let next = if name.is_empty() || self.solo_active(cx).as_deref() == Some(name) {
            None
        } else {
            Some(name.to_string())
        };
        self.repos.update(cx, |repos, _| repos.set_solo(next));
        let graph = self.graph.clone();
        graph.update(cx, |graph, cx| graph.refresh_log(cx));
        self.ensure_refs(cx);
        cx.notify();
    }

    // ---- flows (MenuItem actions call these through entity.update) ----

    pub fn checkout_local(&self, cx: &mut Context<Self>, name: &str) {
        if self.solo_guard(cx, name) {
            return;
        }
        let Some(repo) = self.active_repo(cx) else { return };
        ops::checkout_flow(
            cx,
            &self.ops(),
            &self.ui.clone(),
            repo,
            name.to_string(),
            false,
            name.to_string(),
        );
    }

    pub fn checkout_remote(&self, cx: &mut Context<Self>, name: &str) {
        let target = ops::local_name_for_remote(name);
        if self.solo_guard(cx, name) || self.solo_guard(cx, &target) {
            return;
        }
        let Some(repo) = self.active_repo(cx) else { return };
        ops::checkout_flow(
            cx,
            &self.ops(),
            &self.ui.clone(),
            repo,
            name.to_string(),
            true,
            target,
        );
    }

    fn ask_confirm(&self, cx: &mut Context<Self>, message: String, label: &str, action: ConfirmAction) {
        self.feedback
            .update(cx, |feedback, _| feedback.ask_confirm(message, label, action));
        cx.notify();
    }

    pub fn delete_branch_flow(&self, cx: &mut Context<Self>, name: &str) {
        if self.solo_active(cx).is_some() {
            self.toast(cx, "Unsolo before deleting branches", ToastKind::Warning);
            return;
        }
        let Some(repo) = self.active_repo(cx) else { return };
        self.ask_confirm(
            cx,
            format!("Delete local branch {name}? Commits only on this branch become unreachable."),
            "Delete branch",
            ConfirmAction::DeleteBranch {
                repo,
                name: name.to_string(),
            },
        );
    }

    pub fn delete_remote_branch_flow(&self, cx: &mut Context<Self>, reference: &str) {
        if self.solo_active(cx).is_some() {
            self.toast(cx, "Unsolo before deleting branches", ToastKind::Warning);
            return;
        }
        let Some(repo) = self.active_repo(cx) else { return };
        let label = ops::local_name_for_remote(reference);
        self.ask_confirm(
            cx,
            format!("Delete remote branch {label}? This removes it from the remote for everyone."),
            "Delete",
            ConfirmAction::DeleteRemoteBranch {
                repo,
                reference: reference.to_string(),
            },
        );
    }

    pub fn delete_tag_flow(&self, cx: &mut Context<Self>, name: &str) {
        let Some(repo) = self.active_repo(cx) else { return };
        self.ask_confirm(
            cx,
            format!("Delete local tag {name}? A copy already pushed stays on the remote."),
            "Delete",
            ConfirmAction::DeleteTag {
                repo,
                name: name.to_string(),
            },
        );
    }

    pub fn delete_remote_tag_flow(&self, cx: &mut Context<Self>, name: &str) {
        let Some(repo) = self.active_repo(cx) else { return };
        self.ask_confirm(
            cx,
            format!("Delete remote tag {name}? Removes it from the remote for everyone."),
            "Delete",
            ConfirmAction::DeleteRemoteTag {
                repo,
                name: name.to_string(),
            },
        );
    }

    pub fn push_branch_flow(&self, cx: &mut Context<Self>, name: &str, force: bool) {
        let Some(repo) = self.active_repo(cx) else { return };
        if force {
            self.ask_confirm(
                cx,
                format!("Force push {name}? The remote branch is replaced with your local history. Commits only on the remote are overwritten."),
                "Force push",
                ConfirmAction::ForcePush {
                    repo,
                    branch: Some(name.to_string()),
                },
            );
            return;
        }
        let auth = cano_core::auth::auth_git_env(&self.data_dir);
        let task_repo = repo.clone();
        let task_name = name.to_string();
        ops::run_git_op(
            cx,
            &self.ops(),
            repo,
            format!("Pushed {name}"),
            ToastKind::Push,
            false,
            async move {
                cano_core::git::remotes::push_branch(&task_repo, &task_name, false, &auth)
                    .await
                    .map(|_| false)
            },
        );
    }

    pub fn pull_branch_flow(&self, cx: &mut Context<Self>, name: &str) {
        let Some(repo) = self.active_repo(cx) else { return };
        let auth = cano_core::auth::auth_git_env(&self.data_dir);
        let task_repo = repo.clone();
        let task_name = name.to_string();
        let task_auth = auth.clone();
        ops::run_git_op(
            cx,
            &self.ops(),
            repo,
            format!("Pulled {name}"),
            ToastKind::Pull,
            false,
            async move {
                cano_core::git::remotes::pull_branch(&task_repo, &task_name, &task_auth)
                    .await
                    .map(|_| false)
            },
        );
        // Remote tags may have moved: recheck in the background (stores rule).
        let auth2 = cano_core::auth::auth_git_env(&self.data_dir);
        self.repos.update(cx, |repos, cx| repos.ensure_remote_tags(cx, auth2, true));
    }

    pub fn pull_rebase_flow(&self, cx: &mut Context<Self>, name: &str) {
        let Some(repo) = self.active_repo(cx) else { return };
        let auth = cano_core::auth::auth_git_env(&self.data_dir);
        let task_repo = repo.clone();
        ops::run_git_op(
            cx,
            &self.ops(),
            repo,
            format!("Pulled {name} (rebase)"),
            ToastKind::Pull,
            false,
            async move {
                cano_core::git::remotes::pull(&task_repo, true, &auth)
                    .await
                    .map(|_| false)
            },
        );
    }

    pub fn merge_into_current_flow(&self, cx: &mut Context<Self>, source: &str) {
        let Some(repo) = self.active_repo(cx) else { return };
        let target = self.current_branch(cx);
        if target.is_empty() || target == "HEAD (detached)" {
            return;
        }
        ops::merge_flow(cx, &self.ops(), repo, source.to_string(), target);
    }

    pub fn create_branch_flow(&self, cx: &mut Context<Self>, start: Option<String>) {
        let Some(repo) = self.active_repo(cx) else { return };
        self.feedback.update(cx, |feedback, _| {
            feedback.ask_prompt(PromptRequest {
                label: "Create branch".into(),
                initial: String::new(),
                placeholder: "Branch name".into(),
                confirm_label: "Create".into(),
                action: PromptAction::CreateBranch { repo, start },
            });
        });
        cx.notify();
    }

    pub fn create_tag_flow(&self, cx: &mut Context<Self>, hash: &str) {
        let Some(repo) = self.active_repo(cx) else { return };
        self.feedback.update(cx, |feedback, _| {
            feedback.ask_prompt(PromptRequest {
                label: "Create tag".into(),
                initial: String::new(),
                placeholder: "Tag name".into(),
                confirm_label: "Create".into(),
                action: PromptAction::CreateTag {
                    repo,
                    hash: hash.to_string(),
                },
            });
        });
        cx.notify();
    }

    pub fn apply_stash_flow(&self, cx: &mut Context<Self>, index: u32, pop: bool) {
        let Some(repo) = self.active_repo(cx) else { return };
        let task_repo = repo.clone();
        let done = if pop { "Stash popped" } else { "Stash applied" };
        ops::run_git_op(
            cx,
            &self.ops(),
            repo,
            done.to_string(),
            ToastKind::Stash,
            false,
            async move {
                let result = cano_core::git::branches::apply_stash(&task_repo, index, pop).await?;
                if result.conflicted {
                    return Err(if pop {
                        "Stash applied with conflicts — resolve them; the stash entry was kept".into()
                    } else {
                        "Stash applied with conflicts — resolve them".into()
                    });
                }
                Ok(false)
            },
        );
        // Viewing a stash we just applied/popped: drop the stash view like Vue does.
        self.changes.update(cx, |changes, cx| changes.set_stash_view(cx, None));
    }

    pub fn drop_stash_flow(&self, cx: &mut Context<Self>, index: u32) {
        let Some(repo) = self.active_repo(cx) else { return };
        self.ask_confirm(
            cx,
            format!("Drop stash@{{{index}}}? The stash entry and its saved changes are dropped."),
            "Delete",
            ConfirmAction::DropStash { repo, index },
        );
    }

    pub fn refresh_tags_flow(&self, cx: &mut Context<Self>) {
        let auth = cano_core::auth::auth_git_env(&self.data_dir);
        self.repos.update(cx, |repos, cx| {
            repos.ensure_refs(cx, auth.clone());
            repos.ensure_remote_tags(cx, auth, true);
        });
        cx.notify();
    }

    fn is_double_click(&mut self, section: usize, idx: usize) -> bool {
        let now = Instant::now();
        let is_double = matches!(self.last_click, Some((s, i, t)) if s == section && i == idx && now.duration_since(t) < Duration::from_millis(450));
        self.last_click = Some((section, idx, now));
        is_double
    }

    // ---- menus ----

    fn open_menu(&self, window: &mut Window, cx: &mut Context<Self>, state: MenuState) {
        let menu = self.menu.clone();
        menu.update(cx, |menu, cx| menu.open(window, cx, state));
    }

    fn local_menu_entries(
        &self,
        cx: &mut Context<Self>,
        branch: &BranchInfo,
        has_remote: bool,
        soloed: bool,
        solo_active: bool,
    ) -> Vec<MenuEntry> {
        let entity = cx.entity();
        let name = branch.name.clone();
        let current_name = self.current_branch(cx);
        let sync_disabled = !has_remote || branch.detached == Some(true);
        let mut subtitle_parts: Vec<String> = Vec::new();
        if branch.current {
            subtitle_parts.push("Current branch".into());
        }
        if let Some(a) = branch.ahead {
            if a > 0 {
                subtitle_parts.push(format!("↑{a} ahead"));
            }
        }
        if let Some(b) = branch.behind {
            if b > 0 {
                subtitle_parts.push(format!("↓{b} behind"));
            }
        }
        if !has_remote {
            subtitle_parts.push("No remote".into());
        }
        let _ = subtitle_parts;

        let mut entries: Vec<MenuEntry> = Vec::new();
        entries.push(MenuEntry::Label("Sync".into()));
        {
            let e = entity.clone();
            let n = name.clone();
            let mut item = MenuItem::new("Push", "lucide/arrow-up", MenuTone::Green, Rc::new(move |_w, cx| {
                let _ = e.update(cx, |v, cx| v.push_branch_flow(cx, &n, false));
            }))
            .disabled(sync_disabled);
            if let Some(a) = branch.ahead {
                if a > 0 {
                    item = item.hint(format!("↑{a}"));
                }
            }
            entries.push(MenuEntry::Item(item));
        }
        {
            let e = entity.clone();
            let n = name.clone();
            let mut item = MenuItem::new("Pull", "lucide/arrow-down", MenuTone::Blue, Rc::new(move |_w, cx| {
                let _ = e.update(cx, |v, cx| v.pull_branch_flow(cx, &n));
            }))
            .disabled(sync_disabled);
            if let Some(b) = branch.behind {
                if b > 0 {
                    item = item.hint(format!("↓{b}"));
                }
            }
            entries.push(MenuEntry::Item(item));
        }
        if branch.current {
            let e = entity.clone();
            let n = name.clone();
            entries.push(MenuEntry::Item(
                MenuItem::new("Pull (rebase)", "lucide/git-commit-vertical", MenuTone::Orange, Rc::new(move |_w, cx| {
                    let _ = e.update(cx, |v, cx| v.pull_rebase_flow(cx, &n));
                }))
                .disabled(sync_disabled),
            ));
        }
        if !branch.current {
            entries.push(MenuEntry::Sep);
            entries.push(MenuEntry::Label("Integrate".into()));
            if !current_name.is_empty() && current_name != "HEAD (detached)" {
                let e = entity.clone();
                let n = name.clone();
                let cur = current_name.clone();
                entries.push(MenuEntry::Item(
                    MenuItem::new(
                        format!("Merge {n} into {cur}"),
                        "lucide/git-merge",
                        MenuTone::Teal,
                        Rc::new(move |_w, cx| {
                            let _ = e.update(cx, |v, cx| v.merge_into_current_flow(cx, &n));
                        }),
                    )
                    .disabled(branch.detached == Some(true)),
                ));
            }
            let e = entity.clone();
            let n = name.clone();
            let cur = if current_name.is_empty() {
                "current branch".to_string()
            } else {
                current_name.clone()
            };
            entries.push(MenuEntry::Item(
                MenuItem::new(
                    format!("Rebase {cur} onto this…"),
                    "lucide/list-restart",
                    MenuTone::Teal,
                    Rc::new(move |window, cx| {
                        let _ = e.update(cx, |v, cx| {
                            let rebase = v.rebase.clone();
                            rebase.update(cx, |m, cx| m.open_manual(n.clone(), window, cx));
                        });
                    }),
                )
                .disabled(branch.detached == Some(true)),
            ));
        }
        entries.push(MenuEntry::Sep);
        entries.push(MenuEntry::Label("Branch".into()));
        {
            let e = entity.clone();
            let start = branch.commit_hash.clone();
            entries.push(MenuEntry::Item(MenuItem::new(
                "Create branch from here…",
                "lucide/git-branch-plus",
                MenuTone::Green,
                Rc::new(move |_w, cx| {
                    let _ = e.update(cx, |v, cx| v.create_branch_flow(cx, start.clone()));
                }),
            )));
        }
        {
            let e = entity.clone();
            let hash = branch.commit_hash.clone();
            entries.push(MenuEntry::Item(MenuItem::new(
                "Create tag here…",
                "lucide/tag",
                MenuTone::Orange,
                Rc::new(move |_w, cx| {
                    if let Some(hash) = &hash {
                        let _ = e.update(cx, |v, cx| v.create_tag_flow(cx, hash));
                    }
                }),
            )));
        }
        {
            let e = entity.clone();
            let n = name.clone();
            entries.push(MenuEntry::Item(
                MenuItem::new(
                    if soloed { "Unsolo" } else { "Solo" },
                    "lucide/crosshair",
                    MenuTone::Teal,
                    Rc::new(move |_w, cx| {
                        let _ = e.update(cx, |v, cx| v.toggle_solo(cx, &n));
                    }),
                )
                .disabled(branch.detached == Some(true))
                .hint("view only"),
            ));
        }
        entries.push(MenuEntry::Sep);
        entries.push(MenuEntry::Label("Danger".into()));
        {
            let e = entity.clone();
            let n = name.clone();
            entries.push(MenuEntry::Item(
                MenuItem::new("Force push", "lucide/zap", MenuTone::Red, Rc::new(move |_w, cx| {
                    let _ = e.update(cx, |v, cx| v.push_branch_flow(cx, &n, true));
                }))
                .disabled(sync_disabled)
                .danger(true)
                .desc("Overwrite the remote branch"),
            ));
        }
        {
            let e = entity.clone();
            let n = name.clone();
            entries.push(MenuEntry::Item(
                MenuItem::new("Delete branch", "lucide/trash-2", MenuTone::Red, Rc::new(move |_w, cx| {
                    let _ = e.update(cx, |v, cx| v.delete_branch_flow(cx, &n));
                }))
                .danger(true)
                .disabled(branch.current || branch.detached == Some(true) || solo_active),
            ));
        }
        entries.push(MenuEntry::Sep);
        {
            let e = entity.clone();
            let n = name.clone();
            entries.push(MenuEntry::Item(MenuItem::new(
                "Copy branch name",
                "lucide/copy",
                MenuTone::Neutral,
                Rc::new(move |_w, cx| {
                    let _ = e.update(cx, |v, cx| v.copy_text(cx, &n, "Branch name copied"));
                }),
            )));
        }
        entries
    }

    fn open_local_menu(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        branch: BranchInfo,
        x: f32,
        y: f32,
    ) {
        let (has_remote, soloed, solo_active) = {
            let repos = self.repos.read(cx);
            (
                repos.refs.has_remote,
                repos.graph.solo_branch.as_deref() == Some(branch.name.as_str()),
                repos.graph.solo_branch.is_some(),
            )
        };
        let mut subtitle_parts: Vec<String> = Vec::new();
        if branch.current {
            subtitle_parts.push("Current branch".into());
        }
        if let Some(a) = branch.ahead {
            if a > 0 {
                subtitle_parts.push(format!("↑{a} ahead"));
            }
        }
        if let Some(b) = branch.behind {
            if b > 0 {
                subtitle_parts.push(format!("↓{b} behind"));
            }
        }
        if !has_remote {
            subtitle_parts.push("No remote".into());
        }
        let entries = self.local_menu_entries(cx, &branch, has_remote, soloed, solo_active);
        self.open_menu(
            window,
            cx,
            MenuState::new(
                x,
                y,
                Some(MenuHeader {
                    title: branch.name.clone(),
                    subtitle: subtitle_parts.join(" · "),
                    icon: "lucide/git-branch",
                    tone: MenuTone::Green,
                    mono: false,
                }),
                entries,
            ),
        );
    }

    fn open_remote_menu(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        branch: BranchInfo,
        x: f32,
        y: f32,
    ) {
        let entity = cx.entity();
        let soloed = self.solo_active(cx).as_deref() == Some(branch.name.as_str());
        let solo_any = self.solo_active(cx).is_some();
        let target = ops::local_name_for_remote(&branch.name);
        let mut entries: Vec<MenuEntry> = vec![
            MenuEntry::Item(
                MenuItem::new(
                    format!("Checkout {target}"),
                    "lucide/git-branch",
                    MenuTone::Green,
                    {
                        let e = entity.clone();
                        let n = branch.name.clone();
                        Rc::new(move |_w, cx| {
                            let _ = e.update(cx, |v, cx| v.checkout_remote(cx, &n));
                        })
                    },
                ),
            ),
            MenuEntry::Item(
                MenuItem::new(
                    if soloed { "Unsolo" } else { "Solo" },
                    "lucide/crosshair",
                    MenuTone::Teal,
                    {
                        let e = entity.clone();
                        let n = branch.name.clone();
                        Rc::new(move |_w, cx| {
                            let _ = e.update(cx, |v, cx| v.toggle_solo(cx, &n));
                        })
                    },
                )
                .hint("view only"),
            ),
        ];
        if !solo_any {
            let e = entity.clone();
            let n = branch.name.clone();
            entries.push(MenuEntry::Sep);
            entries.push(MenuEntry::Label("Danger".into()));
            entries.push(MenuEntry::Item(
                MenuItem::new(
                    format!("Delete {}", ops::local_name_for_remote(&branch.name)),
                    "lucide/trash-2",
                    MenuTone::Red,
                    Rc::new(move |_w, cx| {
                        let _ = e.update(cx, |v, cx| v.delete_remote_branch_flow(cx, &n));
                    }),
                )
                .danger(true)
                .desc("Removes the branch from the remote"),
            ));
        }
        self.open_menu(
            window,
            cx,
            MenuState::new(
                x,
                y,
                Some(MenuHeader {
                    title: ops::local_name_for_remote(&branch.name),
                    subtitle: format!("remote · {}", branch.name),
                    icon: "lucide/globe",
                    tone: MenuTone::Blue,
                    mono: false,
                }),
                entries,
            ),
        );
    }

    fn open_tag_menu(&self, window: &mut Window, cx: &mut Context<Self>, tag: TagRef, x: f32, y: f32) {
        let entity = cx.entity();
        let (checking, on_remote, can_push) = {
            let repos = self.repos.read(cx);
            let checking = repos.refs.loading_remote_tags;
            let on_remote = repos.refs.remote_tags.iter().any(|t| t == &tag.name);
            (checking, on_remote, repos.refs.has_remote)
        };
        let subtitle = if checking {
            format!("on {} · checking remote…", tag.hash.chars().take(7).collect::<String>())
        } else if on_remote {
            format!("on {} · on remote", tag.hash.chars().take(7).collect::<String>())
        } else {
            format!("on {} · local only", tag.hash.chars().take(7).collect::<String>())
        };
        let mut entries: Vec<MenuEntry> = Vec::new();
        if !checking && !on_remote && can_push {
            let e = entity.clone();
            let n = tag.name.clone();
            entries.push(MenuEntry::Item(MenuItem::new(
                "Push to remote",
                "lucide/cloud-upload",
                MenuTone::Green,
                Rc::new(move |_w, cx| {
                    let _ = e.update(cx, |v, cx| v.push_tag_flow(cx, &n));
                }),
            )));
        }
        {
            let e = entity.clone();
            let n = tag.name.clone();
            entries.push(MenuEntry::Item(MenuItem::new(
                "Copy tag name",
                "lucide/copy",
                MenuTone::Neutral,
                Rc::new(move |_w, cx| {
                    let _ = e.update(cx, |v, cx| v.copy_text(cx, &n, "Tag name copied"));
                }),
            )));
        }
        entries.push(MenuEntry::Sep);
        entries.push(MenuEntry::Label("Danger".into()));
        if checking {
            entries.push(MenuEntry::Item(
                MenuItem::new("Checking remote…", "lucide/loader-circle", MenuTone::Neutral, Rc::new(|_w, _cx| {}))
                    .disabled(true),
            ));
        } else if on_remote {
            let e = entity.clone();
            let n = tag.name.clone();
            entries.push(MenuEntry::Item(
                MenuItem::new("Delete remote tag", "lucide/trash-2", MenuTone::Red, Rc::new(move |_w, cx| {
                    let _ = e.update(cx, |v, cx| v.delete_remote_tag_flow(cx, &n));
                }))
                .danger(true)
                .desc("Removes it from the remote for everyone"),
            ));
        } else {
            let e = entity.clone();
            let n = tag.name.clone();
            entries.push(MenuEntry::Item(
                MenuItem::new("Delete local tag", "lucide/trash-2", MenuTone::Red, Rc::new(move |_w, cx| {
                    let _ = e.update(cx, |v, cx| v.delete_tag_flow(cx, &n));
                }))
                .danger(true),
            ));
        }
        self.open_menu(
            window,
            cx,
            MenuState::new(
                x,
                y,
                Some(MenuHeader {
                    title: tag.name.clone(),
                    subtitle,
                    icon: "lucide/tag",
                    tone: MenuTone::Orange,
                    mono: false,
                }),
                entries,
            ),
        );
    }

    fn open_stash_menu(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        stash: StashEntry,
        x: f32,
        y: f32,
    ) {
        let entity = cx.entity();
        let idx = stash.index;
        let entries = vec![
            MenuEntry::Item(
                MenuItem::new("Apply", "lucide/download", MenuTone::Green, {
                    let e = entity.clone();
                    Rc::new(move |_w, cx| {
                        let _ = e.update(cx, |v, cx| v.apply_stash_flow(cx, idx, false));
                    })
                })
                .desc("Restore the changes, keep the stash"),
            ),
            MenuEntry::Item(
                MenuItem::new("Pop", "lucide/zap", MenuTone::Blue, {
                    let e = entity.clone();
                    Rc::new(move |_w, cx| {
                        let _ = e.update(cx, |v, cx| v.apply_stash_flow(cx, idx, true));
                    })
                })
                .desc("Restore the changes, then drop the stash"),
            ),
            MenuEntry::Sep,
            MenuEntry::Label("Danger".into()),
            MenuEntry::Item(
                MenuItem::new("Drop stash", "lucide/trash-2", MenuTone::Red, {
                    let e = entity.clone();
                    Rc::new(move |_w, cx| {
                        let _ = e.update(cx, |v, cx| v.drop_stash_flow(cx, idx));
                    })
                })
                .danger(true)
                .desc("Delete the stash entry and its saved changes"),
            ),
        ];
        let text = normalize_stash_message(&stash.message);
        self.open_menu(
            window,
            cx,
            MenuState::new(
                x,
                y,
                Some(MenuHeader {
                    title: format!("stash@{{{idx}}}"),
                    subtitle: text,
                    icon: "lucide/archive",
                    tone: MenuTone::Purple,
                    mono: true,
                }),
                entries,
            ),
        );
    }

    pub fn push_tag_flow(&self, cx: &mut Context<Self>, name: &str) {
        let Some(repo) = self.active_repo(cx) else { return };
        let auth = cano_core::auth::auth_git_env(&self.data_dir);
        let task_repo = repo.clone();
        let task_name = name.to_string();
        ops::run_git_op(
            cx,
            &self.ops(),
            repo,
            "Tag pushed to remote".to_string(),
            ToastKind::Push,
            false,
            async move {
                cano_core::git::remotes::push_tag(&task_repo, &task_name, &auth)
                    .await
                    .map(|_| false)
            },
        );
        let auth2 = cano_core::auth::auth_git_env(&self.data_dir);
        self.repos.update(cx, |repos, cx| repos.ensure_remote_tags(cx, auth2, true));
    }

    // ---- row activation ----

    fn activate_row(&mut self, cx: &mut Context<Self>, section: usize, filtered_idx: usize) {
        // Row handlers pass the filtered (search) index; convert to the source index here.
        let Some(snap) = self.snapshot(cx) else { return };
        let Some(src) = source_index(&snap_ref(&snap), section, filtered_idx) else { return };
        self.focus_idx[section] = Some(filtered_idx);
        let idx = src;
        match section {
            LOCAL => {
                let Some(branch) = snap.branches.as_ref().and_then(|b| b.local.get(idx)).cloned() else { return };
                if self.is_double_click(section, idx) && !branch.current {
                    self.checkout_local(cx, &branch.name.clone());
                    return;
                }
                if let Some(hash) = self.hash_for_branch(cx, &branch, false) {
                    self.locate_hash(cx, &hash);
                }
            }
            REMOTE => {
                let Some(branch) = snap.branches.as_ref().and_then(|b| b.remote.get(idx)).cloned() else { return };
                if self.is_double_click(section, idx) {
                    self.checkout_remote(cx, &branch.name.clone());
                    return;
                }
                if let Some(hash) = self.hash_for_branch(cx, &branch, true) {
                    self.locate_hash(cx, &hash);
                }
            }
            TAGS => {
                let Some(tag) = snap.tags.get(idx) else { return };
                let hash = tag.hash.clone();
                self.locate_hash(cx, &hash);
            }
            _ => {
                let Some(stash) = snap.stashes.get(idx).map(|s| StashEntry {
                    index: s.index,
                    hash: s.hash.clone(),
                    date: s.date.clone(),
                    message: s.message.clone(),
                }) else { return };
                let current = self.changes.read(cx).stash_view_hash();
                let next = if current.as_deref() == Some(stash.hash.as_str()) {
                    None
                } else {
                    Some(crate::views::changes::StashView {
                        hash: stash.hash.clone(),
                        date: stash.date.clone(),
                        message: stash.message.clone(),
                        repo: self.active_repo(cx).unwrap_or_default(),
                    })
                };
                self.changes.update(cx, |changes, cx| changes.set_stash_view(cx, next));
            }
        }
        cx.notify();
    }

    fn open_row_menu(&mut self, window: &mut Window, cx: &mut Context<Self>, section: usize, filtered_idx: usize, x: f32, y: f32) {
        let Some(snap) = self.snapshot(cx) else { return };
        let Some(idx) = source_index(&snap_ref(&snap), section, filtered_idx) else { return };
        self.focus_idx[section] = Some(filtered_idx);
        match section {
            LOCAL => {
                if let Some(branch) = snap.branches.as_ref().and_then(|b| b.local.get(idx)).cloned() {
                    self.open_local_menu(window, cx, branch, x, y);
                }
            }
            REMOTE => {
                if let Some(branch) = snap.branches.as_ref().and_then(|b| b.remote.get(idx)).cloned() {
                    self.open_remote_menu(window, cx, branch, x, y);
                }
            }
            TAGS => {
                if let Some(tag) = snap.tags.get(idx).map(|t| TagRef {
                    name: t.name.clone(),
                    hash: t.hash.clone(),
                }) {
                    self.open_tag_menu(window, cx, tag, x, y);
                }
            }
            _ => {
                if let Some(stash) = snap.stashes.get(idx).map(|s| StashEntry {
                    index: s.index,
                    hash: s.hash.clone(),
                    date: s.date.clone(),
                    message: s.message.clone(),
                }) {
                    self.open_stash_menu(window, cx, stash, x, y);
                }
            }
        }
    }

    fn row_count(&self, cx: &Context<Self>, section: usize, query: &str) -> usize {
        let repos = self.repos.read(cx);
        let q = query.to_lowercase();
        match section {
            LOCAL => repos
                .refs
                .branches
                .as_ref()
                .map(|b| b.local.iter().filter(|br| q.is_empty() || br.name.to_lowercase().contains(&q)).count())
                .unwrap_or(0),
            REMOTE => repos
                .refs
                .branches
                .as_ref()
                .map(|b| b.remote.iter().filter(|br| q.is_empty() || br.name.to_lowercase().contains(&q)).count())
                .unwrap_or(0),
            TAGS => repos.refs.tags.iter().filter(|t| q.is_empty() || t.name.to_lowercase().contains(&q)).count(),
            _ => repos
                .refs
                .stashes
                .iter()
                .filter(|s| q.is_empty() || normalize_stash_message(&s.message).to_lowercase().contains(&q))
                .count(),
        }
    }

    fn on_section_key(
        &mut self,
        section: usize,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = ev.keystroke.key.as_str();
        let query = self.search_input.read(cx).value();
        let count = self.row_count(cx, section, &query);
        if count == 0 {
            return;
        }
        let current = self.focus_idx[section];
        let mods = ev.keystroke.modifiers;
        if (key == "f10" && mods.shift) || key == "contextmenu" {
            let idx = current.unwrap_or(0);
            // GPUI gives no row bounds to key handlers; anchor near the pointer instead
            // (the menu clamps itself into the window).
            let pos = window.mouse_position();
            self.open_row_menu(window, cx, section, idx, pos.x.as_f32(), pos.y.as_f32());
            return;
        }
        let next = match key {
            "down" => Some(current.map(|i| (i + 1).min(count - 1)).unwrap_or(0)),
            "up" => Some(current.map(|i| i.saturating_sub(1)).unwrap_or(0)),
            "home" => Some(0),
            "end" => Some(count - 1),
            "enter" | "space" => {
                let idx = current.unwrap_or_else(|| {
                    // Default: the current branch row (local) or the first row.
                    if section == LOCAL {
                        self.snapshot(cx)
                            .and_then(|s| s.branches.and_then(|b| b.local.iter().position(|br| br.current)))
                            .unwrap_or(0)
                    } else {
                        0
                    }
                });
                self.activate_row(cx, section, idx);
                return;
            }
            _ => return,
        };
        if let Some(idx) = next {
            self.focus_idx[section] = Some(idx);
            let strategy = if key == "up" || key == "home" {
                ScrollStrategy::Top
            } else {
                ScrollStrategy::Bottom
            };
            self.scrolls[section].scroll_to_item(idx, strategy);
            cx.notify();
        }
    }

    fn snapshot(&self, cx: &Context<Self>) -> Option<SidebarSnap> {
        let repos = self.repos.read(cx);
        let active = repos.active_path()?;
        let refs_ok = repos.refs_for.as_deref() == Some(active.as_str());
        let ui = self.ui.read(cx).clone();
        let query = self.search_input.read(cx).value().trim().to_lowercase();
        Some(SidebarSnap {
            branches: if refs_ok { repos.refs.branches.clone() } else { None },
            tags: if refs_ok { repos.refs.tags.clone() } else { Arc::from([]) },
            stashes: if refs_ok { repos.refs.stashes.clone() } else { Arc::from([]) },
            has_remote: refs_ok && repos.refs.has_remote,
            loading_remote_tags: repos.refs.loading_remote_tags,
            solo: repos.graph.solo_branch.clone(),
            current_branch: repos.active_tab().map(|t| t.branch.clone()).unwrap_or_default(),
            tab_color: repos
                .active_tab()
                .and_then(|t| ui.repo_tab_colors.get(&t.path))
                .map(|hex| tab_color_hex(hex)),
            query,
            searching: !self.search_input.read(cx).value().trim().is_empty(),
            selected_stash: self.changes.read(cx).stash_view_hash(),
        })
    }
}

fn tab_color_hex(hex: &str) -> Hsla {
    let bytes = hex.strip_prefix('#').unwrap_or(hex);
    if bytes.len() == 6
        && let Ok(v) = u32::from_str_radix(bytes, 16)
    {
        return theme::hsla((v << 8) | 0xff);
    }
    theme::hsla(0x00c7beff)
}

pub fn normalize_stash_message(message: &str) -> String {
    let text = message.trim();
    if let Some(rest) = text.strip_prefix("On ") {
        if let Some((_, after)) = rest.split_once(": ") {
            return after.trim().to_string();
        }
    }
    text.to_string()
}

fn stash_branch(message: &str) -> Option<String> {
    let rest = message.trim().strip_prefix("On ")?;
    let (branch, _) = rest.split_once(": ")?;
    Some(branch.to_string())
}

struct SidebarSnap {
    branches: Option<Arc<BranchList>>,
    tags: Arc<[TagRef]>,
    stashes: Arc<[StashEntry]>,
    has_remote: bool,
    loading_remote_tags: bool,
    solo: Option<String>,
    current_branch: String,
    tab_color: Option<Hsla>,
    query: String,
    searching: bool,
    selected_stash: Option<String>,
}

impl Render for SidebarView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_refs(cx);
        // Hover-spawned peek opens have no Window at hand; focus the section body here.
        if self.peek_open && self.peek_focus_pending {
            self.peek_focus_pending = false;
            let handle = self.focus_handles[self.peek_section].clone();
            window.focus(&handle, cx);
        }
        let theme = theme::active(cx);
        let ui = self.ui.read(cx).clone();
        let scale = (ui.font_size as f32 / 14.0) * (ui.zoom as f32 / 100.0);
        if ui.sidebar_mini {
            self.render_rail(cx, window, &theme, scale, &ui)
        } else {
            self.render_panel(cx, &theme, scale, &ui, false)
        }
        .into_any_element()
    }
}

impl SidebarView {
    fn render_rail(
        &mut self,
        cx: &mut Context<Self>,
        window: &mut Window,
        theme: &Theme,
        scale: f32,
        ui: &UiSettings,
    ) -> Div {
        let _ = window;
        let icons: [(&str, &str); 4] = [
            ("lucide/git-branch", "Local branches"),
            ("lucide/globe", "Remote branches"),
            ("lucide/tag", "Tags"),
            ("lucide/archive", "Stashes"),
        ];
        let mut rail = div()
            .relative()
            .w(px(64.0))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(16.0))
            .pb(px(9.0))
            .gap(px(5.0))
            .bg(theme.surface_0)
            .on_mouse_exit(cx.listener(|view, _ev, _w, cx| {
                if !view.peek_pinned {
                    view.hover_seq += 1;
                    view.peek_open = false;
                    cx.notify();
                }
            }))
            .child(
                div()
                    .size(px(28.0))
                    .mb(px(5.0))
                    .rounded(px(8.0))
                    .flex_none()
                    .child(img(LOGO_PATH).w_full().h_full()),
            );
        for (i, (icon_name, label)) in icons.iter().enumerate() {
            let active = self.peek_open && self.peek_section == i;
            let handle = self.focus_handles[i].clone();
            rail = rail.child(
                div()
                    .id(SharedString::from(format!("rail-{i}")))
                    .size(px(32.0))
                    .rounded_full()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .border_1()
                    .border_color(if active {
                        theme::tint(theme.teal, 0.30)
                    } else {
                        theme::with_alpha(theme.surface_0, 0.0)
                    })
                    .bg(if active {
                        theme::tint(theme.teal, 0.14)
                    } else {
                        theme::with_alpha(theme.surface_0, 0.0)
                    })
                    .hover(move |style| style.bg(theme.surface_hover))
                    .on_mouse_move(cx.listener(move |view, _ev: &MouseMoveEvent, _window, cx| {
                        view.hover_seq += 1;
                        let seq = view.hover_seq;
                        cx.spawn(async move |this, cx| {
                            cx.background_executor()
                                .timer(Duration::from_millis(200))
                                .await;
                            let _ = this.update(cx, |view, cx| {
                                if view.hover_seq == seq && !view.peek_pinned {
                                    view.open_peek(i, false, cx);
                                }
                            });
                        })
                        .detach();
                    }))
                    .on_click(cx.listener(move |view, _ev, _window, cx| {
                        if view.peek_open && view.peek_pinned && view.peek_section == i {
                            view.peek_open = false;
                            view.peek_pinned = false;
                            cx.notify();
                        } else {
                            view.open_peek(i, true, cx);
                        }
                    }))
                    .child(icon(icon_name, 19.0, if active { theme.teal } else { theme.text_muted })),
            );
            let _ = handle;
            let _ = label;
        }
        rail = rail.child(div().flex_1());
        let on_settings = self.on_settings.clone();
        rail = rail.child(
            div()
                .id("rail-settings")
                .size(px(32.0))
                .rounded_full()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |style| style.bg(theme.surface_hover))
                .on_click(cx.listener(move |_view, _ev, window, cx| {
                    if let Some(open) = &on_settings {
                        open(crate::state::feedback::SettingsTabKind::General, window, cx);
                    }
                }))
                .child(icon("lucide/settings", 18.0, theme.text_muted)),
        );
        if self.peek_open {
            // Deferred so the panel paints over the graph (the Vue peek's z-index: 8) instead of under it.
            rail = rail.child(deferred(self.render_panel(cx, theme, scale, ui, true)).with_priority(1));
        }
        rail
    }

    fn render_panel(
        &mut self,
        cx: &mut Context<Self>,
        theme: &Theme,
        scale: f32,
        ui: &UiSettings,
        peek: bool,
    ) -> Div {
        let Some(snap) = self.snapshot(cx) else {
            return div();
        };
        let self_entity = cx.entity();
        let mut panel = div()
            .flex()
            .flex_col()
            .pt(px(16.0))
            .bg(theme.surface_0)
            .font(theme.ui_font())
            .text_size(px(13.0 * scale))
            .text_color(theme.text);
        panel = if peek {
            panel
                .absolute()
                .occlude()
                .left(px(0.0))
                .top(px(0.0))
                .w(px(ui.sidebar_width))
                .h_full()
                .border_r_1()
                .border_color(theme.line)
                .shadow(vec![gpui::BoxShadow::new(px(0.0), px(12.0), theme.shadow).blur_radius(px(32.0))])
        } else {
            panel.w_full().h_full()
        };
        // Toolbar: brand + search + collapse-all.
        let all_collapsed =
            !ui.sidebar_sections.local && !ui.sidebar_sections.remote && !ui.sidebar_sections.tags && !ui.sidebar_sections.stashes;
        let toolbar = div()
            .h(px(28.0))
            .mx(px(18.0))
            .mb(px(18.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .flex_none()
            .child(
                div()
                    .size(px(28.0))
                    .rounded(px(8.0))
                    .flex_none()
                    .child(img(LOGO_PATH).w_full().h_full()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(px(28.0))
                    .px(px(12.0))
                    .rounded_full()
                    .bg(theme.surface_1)
                    .border_1()
                    .border_color(theme.line_soft)
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(px(11.5 * scale))
                    .text_color(theme.text)
                    .child(icon("lucide/search", 12.0, theme.text_muted))
                    .child(div().flex_1().min_w_0().h_full().child(self.search_input.clone())),
            )
            .child(
                div()
                    .id("sidebar-collapse-all")
                    .size(px(28.0))
                    .rounded_full()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme.surface_hover))
                    .on_click(cx.listener(|view, _ev, _w, cx| view.toggle_all_sections(cx)))
                    .child(icon(
                        if all_collapsed {
                            "lucide/chevrons-up-down"
                        } else {
                            "lucide/chevrons-down-up"
                        },
                        14.0,
                        if all_collapsed { theme.green } else { theme.text_secondary },
                    )),
            );
        panel = panel.child(toolbar);
        for section in 0..4 {
            panel = panel.child(self.render_section(cx, theme, scale, ui, &snap, section));
        }
        // Bottom: zoom + version + settings.
        let zoom_entity = self_entity.clone();
        let ui_clone = ui.clone();
        let on_settings = self.on_settings.clone();
        // Update button (Vue `.update-version-btn`): green icon button that
        // appears only while an update is available / downloading / staged.
        let updater_btn: Option<gpui::AnyElement> = {
            let updater = self.updater.clone();
            match self.updater.read(cx).status.clone() {
                UpdateStatus::Available { tag, html_url, .. } => Some(
                    div()
                        .id("sidebar-update-btn")
                        .size(px(28.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |style| style.bg(theme.surface_hover))
                        .on_click(cx.listener(move |_view, _ev: &gpui::ClickEvent, _w, cx| {
                            updater.update(cx, |store, cx| store.download(tag.clone(), html_url.clone(), cx));
                        }))
                        .child(icon("lucide/circle-arrow-up", 17.0, theme.green))
                        .into_any_element(),
                ),
                UpdateStatus::Downloading { pct, .. } => Some(
                    div()
                        .id("sidebar-update-btn")
                        .relative()
                        .size(px(28.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("lucide/loader-circle", 17.0, theme.green))
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .bottom(px(0.0))
                                .text_size(px(8.0))
                                .text_center()
                                .text_color(theme.green)
                                .child(format!("{pct}")),
                        )
                        .into_any_element(),
                ),
                UpdateStatus::Downloaded { .. } => Some(
                    div()
                        .id("sidebar-update-btn")
                        .size(px(28.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |style| style.bg(theme.surface_hover))
                        .on_click(cx.listener(move |_view, _ev: &gpui::ClickEvent, _w, cx| {
                            updater.update(cx, |store, cx| store.install(cx));
                        }))
                        .child(icon("lucide/rotate-cw", 17.0, theme.green))
                        .into_any_element(),
                ),
                _ => None,
            }
        };
        let mut bottom = div()
            .mt_auto()
            .mx(px(6.0))
            .px(px(4.0))
            .py(px(8.0))
            .flex()
            .items_center()
            .gap(px(4.0))
            .flex_none()
            .child(
                div()
                    .id("sidebar-zoom-btn")
                    .h(px(28.0))
                    .px(px(11.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme.surface_hover))
                    .on_click(cx.listener(move |view, _ev, window, cx| {
                        let menu = view.menu.clone();
                        let ui_e = view.ui.clone();
                        let pos = window.mouse_position();
                        let mut entries: Vec<MenuEntry> = Vec::new();
                        for value in [70, 80, 90, 100, 110, 125, 140, 150] {
                            let active = ui_clone.zoom == value;
                            let ui_item = ui_e.clone();
                            let item = MenuItem::new(
                                format!("{value}%"),
                                if active { "lucide/check" } else { "lucide/dot" },
                                if active { MenuTone::Teal } else { MenuTone::Neutral },
                                Rc::new(move |_w, cx| {
                                    let _ = ui_item.update(cx, |ui, _| {
                                        ui.zoom = value;
                                        ui.save();
                                    });
                                }),
                            );
                            entries.push(MenuEntry::Item(item));
                        }
                        menu.update(cx, |menu, cx| {
                            menu.open(
                                window,
                                cx,
                                MenuState::new(
                                    pos.x.as_f32(),
                                    pos.y.as_f32() - 290.0,
                                    Some(MenuHeader {
                                        title: "UI zoom".into(),
                                        subtitle: String::new(),
                                        icon: "lucide/zoom-in",
                                        tone: MenuTone::Teal,
                                        mono: false,
                                    }),
                                    entries,
                                ),
                            )
                        });
                        let _ = zoom_entity.clone();
                    }))
                    .child(icon("lucide/zoom-in", 15.0, theme.text_secondary))
                    .child(
                        div()
                            .text_size(px(11.0 * scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_secondary)
                            .child(format!("{}%", ui.zoom)),
                    )
                    .child(icon("lucide/chevron-up", 12.0, theme.text_muted)),
            )
            .child(div().flex_1())
            .child(div().w(px(1.0)).h(px(15.0)).flex_none().bg(theme.line_soft))
            .child(
                div()
                    .text_size(px(10.0 * scale))
                    .text_color(theme.text_muted)
                    .child(format!("Version: {}", env!("CARGO_PKG_VERSION"))),
            );
        if let Some(btn) = updater_btn {
            bottom = bottom
                .child(div().w(px(1.0)).h(px(15.0)).flex_none().bg(theme.line_soft))
                .child(btn);
        }
        bottom = bottom
            .child(div().w(px(1.0)).h(px(15.0)).flex_none().bg(theme.line_soft))
            .child(
                div()
                    .id("sidebar-settings-btn")
                    .size(px(28.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme.surface_hover))
                    .on_click(cx.listener(move |_view, _ev, window, cx| {
                        if let Some(open) = &on_settings {
                            open(crate::state::feedback::SettingsTabKind::General, window, cx);
                        }
                    }))
                    .child(icon("lucide/settings-2", 17.0, theme.text_secondary)),
            );
        panel = panel.child(bottom);
        panel
    }

    fn render_section(
        &mut self,
        cx: &mut Context<Self>,
        theme: &Theme,
        scale: f32,
        ui: &UiSettings,
        snap: &SidebarSnap,
        section: usize,
    ) -> Div {
        let expanded = self.section_expanded(cx, section) || snap.searching;
        let count = match section {
            LOCAL => snap.branches.as_ref().map(|b| b.local.len()).unwrap_or(0),
            REMOTE => snap.branches.as_ref().map(|b| b.remote.len()).unwrap_or(0),
            TAGS => snap.tags.len(),
            _ => snap.stashes.len(),
        };
        let pinned = ui
            .sidebar_section_heights
            .get(self.active_repo(cx).as_deref().unwrap_or(""))
            .and_then(|m| m.get(SECTION_KEYS[section]))
            .copied();
        let mut sec = div().flex().flex_col().min_h_0();
        if section > 0 {
            sec = sec.border_t_1().border_color(theme.line_soft);
        }
        sec = if expanded {
            match pinned {
                Some(h) => sec.h(px(h)).flex_none(),
                None => sec.flex_1().min_h(px(72.0)),
            }
        } else {
            sec.flex_none()
        };
        // Header (30px, flat language: muted title, count right-aligned plain text).
        let toggle_icon = if expanded { "lucide/chevron-down" } else { "lucide/chevron-right" };
        let mut header = div()
            .id(SharedString::from(format!("sidebar-section-{section}")))
            .h(px(30.0))
            .pl(px(15.0))
            .pr(px(8.0))
            .flex()
            .items_center()
            .gap(px(3.0))
            .flex_none()
            .cursor_pointer()
            .on_click(cx.listener(move |view, _ev, _w, cx| {
                let now = !view.section_expanded(cx, section);
                view.set_section_expanded(section, now, cx);
                cx.notify();
            }))
            .child(icon(toggle_icon, 13.0, theme.text_muted))
            .child(
                div()
                    .text_size(px(10.0 * scale))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(theme.text_muted)
                    .child(SECTION_TITLES[section].to_string()),
            )
            .child(div().flex_1())
            .child(
                div()
                    .mr(px(10.0))
                    .text_size(px(10.0 * scale))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.text_muted)
                    .child(count.to_string()),
            );
        if section == REMOTE && !snap.has_remote && snap.branches.is_some() {
            let on_settings = self.on_settings.clone();
            header = header.child(
                div()
                    .id("sidebar-remote-settings")
                    .size(px(22.0))
                    .mr(px(8.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme::tint(theme.teal, 0.15)))
                    .on_click(cx.listener(move |_view, _ev, window, cx| {
                        cx.stop_propagation();
                        if let Some(open) = &on_settings {
                            open(crate::state::feedback::SettingsTabKind::Remotes, window, cx);
                        }
                    }))
                    .child(icon("lucide/settings-2", 13.0, theme.teal)),
            );
        }
        if section == TAGS {
            let refreshing = snap.loading_remote_tags;
            let tags_entity = cx.entity();
            header = header.child(
                div()
                    .id("sidebar-tags-refresh")
                    .size(px(22.0))
                    .mr(px(8.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme::tint(theme.orange, 0.15)))
                    .on_click(cx.listener(move |_view, _ev, _w, cx| {
                        cx.stop_propagation();
                        let e = tags_entity.clone();
                        let _ = e.update(cx, |v, cx| v.refresh_tags_flow(cx));
                    }))
                    .child(icon(
                        "lucide/rotate-cw",
                        13.0,
                        if refreshing { theme.text_muted } else { theme.orange },
                    )),
            );
        }
        sec = sec.child(header);
        if expanded {
            sec = sec.child(self.section_body(cx, theme, scale, snap, section));
        }
        sec
    }

    fn section_body(
        &mut self,
        cx: &mut Context<Self>,
        theme: &Theme,
        scale: f32,
        snap: &SidebarSnap,
        section: usize,
    ) -> Div {
        // Filtered views (search applies across sections).
        let q = &snap.query;
        let filtered_count = self.row_count(cx, section, q);
        let body_h = div()
            .flex_1()
            .min_h_0()
            .relative()
            .pb(px(6.0))
            .track_focus(&self.focus_handles[section].clone())
            .on_key_down(cx.listener(move |view, ev: &KeyDownEvent, window, cx| {
                view.on_section_key(section, ev, window, cx);
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(move |view, _ev, window, cx| {
                let handle = view.focus_handles[section].clone();
                window.focus(&handle, cx);
            }));
        // Record the body top for keyboard-menu positioning (absolute-ish window coords are
        // approximated from the last render's stored value; refreshed below via bounds in
        // render_section caller is complex — store during this render using window bounds
        // is unavailable here, so tops are updated in render() through bounds_of_body).
        let _ = &filtered_count;
        match section {
            REMOTE if snap.branches.as_ref().map(|b| b.remote.is_empty()) == Some(true) => {
                return body_h.child(
                    div()
                        .px(px(16.0))
                        .py(px(6.0))
                        .text_size(px(11.0 * scale))
                        .text_color(theme.text_muted)
                        .child(if snap.has_remote {
                            "Fetch a remote to see branches".to_string()
                        } else {
                            "No remote configured".to_string()
                        }),
                );
            }
            TAGS if snap.tags.is_empty() && !snap.loading_remote_tags => {
                return body_h.child(
                    div()
                        .px(px(16.0))
                        .py(px(6.0))
                        .text_size(px(11.0 * scale))
                        .text_color(theme.text_muted)
                        .child("No tags yet".to_string()),
                );
            }
            STASHES if snap.stashes.is_empty() => {
                return body_h.child(
                    div()
                        .px(px(16.0))
                        .py(px(6.0))
                        .text_size(px(11.0 * scale))
                        .text_color(theme.text_muted)
                        .child("No stashes".to_string()),
                );
            }
            _ => {}
        }
        if section == TAGS && snap.loading_remote_tags && snap.tags.is_empty() {
            return body_h.child(
                div()
                    .px(px(16.0))
                    .py(px(6.0))
                    .text_size(px(11.0 * scale))
                    .text_color(theme.text_muted)
                    .child("Loading remote tags…".to_string()),
            );
        }
        let snap_rc = Rc::new(SidebarListSnap {
            snap: snap_ref(snap),
            theme: *theme,
            scale,
            focus_idx: self.focus_idx[section],
            entity: cx.entity(),
        });
        let count = filtered_count;
        let scroll = self.scrolls[section].clone();
        let list_snap = snap_rc.clone();
        body_h.child(
            uniform_list(
                SharedString::from(format!("sidebar-list-{section}")),
                count,
                move |range, _window, _cx| {
                    range
                        .map(|idx| sidebar_row(&list_snap, section, idx).into_any_element())
                        .collect::<Vec<_>>()
                },
            )
            .track_scroll(&scroll)
            .w_full()
            .h_full(),
        )
    }
}

fn snap_ref(snap: &SidebarSnap) -> SidebarSnapRef {
    SidebarSnapRef {
        branches: snap.branches.clone(),
        tags: snap.tags.clone(),
        stashes: snap.stashes.clone(),
        solo: snap.solo.clone(),
        current_branch: snap.current_branch.clone(),
        tab_color: snap.tab_color,
        query: snap.query.clone(),
        selected_stash: snap.selected_stash.clone(),
    }
}

#[derive(Clone)]
struct SidebarSnapRef {
    branches: Option<Arc<BranchList>>,
    tags: Arc<[TagRef]>,
    stashes: Arc<[StashEntry]>,
    solo: Option<String>,
    current_branch: String,
    tab_color: Option<Hsla>,
    query: String,
    selected_stash: Option<String>,
}

struct SidebarListSnap {
    snap: SidebarSnapRef,
    theme: Theme,
    scale: f32,
    focus_idx: Option<usize>,
    entity: Entity<SidebarView>,
}

fn filtered_indices(snap: &SidebarSnapRef, section: usize) -> Vec<usize> {
    let q = &snap.query;
    match section {
        LOCAL => snap
            .branches
            .as_ref()
            .map(|b| {
                b.local
                    .iter()
                    .enumerate()
                    .filter(|(_, br)| q.is_empty() || br.name.to_lowercase().contains(q))
                    .map(|(i, _)| i)
                    .collect()
            })
            .unwrap_or_default(),
        REMOTE => snap
            .branches
            .as_ref()
            .map(|b| {
                b.remote
                    .iter()
                    .enumerate()
                    .filter(|(_, br)| q.is_empty() || br.name.to_lowercase().contains(q))
                    .map(|(i, _)| i)
                    .collect()
            })
            .unwrap_or_default(),
        TAGS => snap
            .tags
            .iter()
            .enumerate()
            .filter(|(_, t)| q.is_empty() || t.name.to_lowercase().contains(q))
            .map(|(i, _)| i)
            .collect(),
        _ => snap
            .stashes
            .iter()
            .enumerate()
            .filter(|(_, s)| q.is_empty() || normalize_stash_message(&s.message).to_lowercase().contains(q))
            .map(|(i, _)| i)
            .collect(),
    }
}

/// `filtered` index → source index for the section.
fn source_index(snap: &SidebarSnapRef, section: usize, filtered_idx: usize) -> Option<usize> {
    filtered_indices(snap, section).get(filtered_idx).copied()
}

fn sidebar_row(snap: &Rc<SidebarListSnap>, section: usize, filtered_idx: usize) -> Stateful<Div> {
    let theme = &snap.theme;
    let scale = snap.scale;
    let Some(src) = source_index(&snap.snap, section, filtered_idx) else {
        return div()
            .id(SharedString::from(format!("sidebar-row-{section}-{filtered_idx}")))
            .h(px(34.0 * scale));
    };
    let entity = snap.entity.clone();
    let snap_entity_clone = snap.entity.clone();
    let focused = snap.focus_idx == Some(filtered_idx);
    let total_h = if section == STASHES { 36.0 } else { 34.0 };
    let outer = div()
        .id(SharedString::from(format!("sidebar-row-wrap-{section}-{filtered_idx}")))
        .h(px(total_h * scale))
        .px(px(6.0))
        .py(px(2.0));
    let mut row = div()
        .id(SharedString::from(format!("sidebar-row-{section}-{filtered_idx}")))
        .h_full()
        .w_full()
        .pl(px(9.0))
        .pr(px(11.0))
        .rounded_full()
        .flex()
        .items_center()
        .gap(px(8.0))
        .cursor_pointer()
        .bg(if focused {
            theme::mix(theme.surface_1, theme.teal, 0.14)
        } else {
            theme::with_alpha(theme.surface_0, 0.0)
        })
        .hover(move |style| style.bg(theme.surface_hover))
        .on_click(move |_ev, _w, cx| {
            let _ = entity.update(cx, |view, cx| view.activate_row(cx, section, filtered_idx));
        })
        .on_mouse_down(MouseButton::Right, move |ev, window, cx| {
            let _ = snap_entity_clone.update(cx, |view, cx| {
                view.open_row_menu(
                    window,
                    cx,
                    section,
                    filtered_idx,
                    ev.position.x.as_f32(),
                    ev.position.y.as_f32(),
                )
            });
        });

    let solo = &snap.snap.solo;
    match section {
        LOCAL => {
            let branch = &snap.snap.branches.as_ref().unwrap().local[src];
            let dimmed = solo.is_some() && solo.as_deref() != Some(branch.name.as_str());
            let text_color = if dimmed {
                theme.text_muted
            } else {
                theme.text_secondary
            };
            if branch.current {
                row = row.child(
                    div()
                        .size(px(9.0))
                        .mx(px(2.5))
                        .rounded_full()
                        .flex_none()
                        .bg(snap.snap.tab_color.unwrap_or(theme.green)),
                );
            } else {
                row = row.child(icon("lucide/git-branch", 14.0, theme.text_muted));
            }
            let name_html = if branch.detached == Some(true) {
                format!("HEAD {}", branch.name)
            } else {
                branch.name.clone()
            };
            row = row.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(12.0 * scale))
                    .font_weight(if branch.current {
                        gpui::FontWeight::SEMIBOLD
                    } else {
                        gpui::FontWeight::NORMAL
                    })
                    .text_color(text_color)
                    .child(name_html),
            );
            if branch.ahead.unwrap_or(0) > 0 || branch.behind.unwrap_or(0) > 0 {
                row = row.child(
                    div()
                        .flex_none()
                        .flex()
                        .gap(px(4.0))
                        .font(theme.mono_font())
                        .text_size(px(10.0 * scale))
                        .child(if branch.ahead.unwrap_or(0) > 0 {
                            div()
                                .text_color(theme.green)
                                .child(format!("↑{}", branch.ahead.unwrap_or(0)))
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        })
                        .child(if branch.behind.unwrap_or(0) > 0 {
                            div()
                                .text_color(theme.orange)
                                .child(format!("↓{}", branch.behind.unwrap_or(0)))
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        }),
                );
            }
            if solo.as_deref() == Some(branch.name.as_str()) {
                let e = snap.entity.clone();
                row = row.child(
                    div()
                        .id(SharedString::from(format!("sidebar-solo-exit-{src}")))
                        .size(px(20.0))
                        .rounded_full()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |style| style.bg(theme.surface_hover))
                        .on_click(move |_ev, _w, cx| {
                            cx.stop_propagation();
                            let _ = e.update(cx, |view, cx| view.toggle_solo(cx, ""));
                            // toggle_solo("") unsolos nothing; use set via empty guard below.
                        })
                        .child(icon("lucide/crosshair", 12.0, theme.teal)),
                );
            } else if !branch.current && solo.is_none() {
                let e = snap.entity.clone();
                let name = branch.name.clone();
                row = row.child(
                    div()
                        .id(SharedString::from(format!("sidebar-del-branch-{src}")))
                        .size(px(20.0))
                        .rounded_full()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |style| style.bg(theme::tint(theme.red, 0.15)))
                        .on_click(move |_ev, _w, cx| {
                            cx.stop_propagation();
                            let n = name.clone();
                            let _ = e.update(cx, |view, cx| view.delete_branch_flow(cx, &n));
                        })
                        .child(icon("lucide/trash-2", 12.0, theme.red)),
                );
            }
        }
        REMOTE => {
            let branch = &snap.snap.branches.as_ref().unwrap().remote[src];
            let dimmed = solo.is_some() && solo.as_deref() != Some(branch.name.as_str());
            let target = ops::local_name_for_remote(&branch.name);
            let is_current = snap.snap.current_branch == target;
            let text_color = if is_current {
                theme.text
            } else if dimmed {
                theme.text_muted
            } else {
                theme.text_secondary
            };
            row = row.child(icon("lucide/globe", 14.0, if is_current { theme.teal } else { theme.text_muted }));
            row = row.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(12.0 * scale))
                    .text_color(text_color)
                    .child(ops::local_name_for_remote(&branch.name)),
            );
            if solo.as_deref() == Some(branch.name.as_str()) {
                let e = snap.entity.clone();
                row = row.child(
                    div()
                        .id(SharedString::from(format!("sidebar-solo-exit-r{src}")))
                        .size(px(20.0))
                        .rounded_full()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |style| style.bg(theme.surface_hover))
                        .on_click(move |_ev, _w, cx| {
                            cx.stop_propagation();
                            let _ = e.update(cx, |view, cx| view.toggle_solo(cx, ""));
                        })
                        .child(icon("lucide/crosshair", 12.0, theme.teal)),
                );
            } else if solo.is_none() {
                let e = snap.entity.clone();
                let name = branch.name.clone();
                row = row.child(
                    div()
                        .id(SharedString::from(format!("sidebar-del-remote-{src}")))
                        .size(px(20.0))
                        .rounded_full()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |style| style.bg(theme::tint(theme.red, 0.15)))
                        .on_click(move |_ev, _w, cx| {
                            cx.stop_propagation();
                            let n = name.clone();
                            let _ = e.update(cx, |v, cx| v.delete_remote_branch_flow(cx, &n));
                        })
                        .child(icon("lucide/trash-2", 12.0, theme.red)),
                );
            }
        }
        TAGS => {
            let tag = &snap.snap.tags[src];
            row = row.child(icon("lucide/tag", 13.0, theme.orange));
            row = row.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(12.0 * scale))
                    .text_color(theme.text_secondary)
                    .child(tag.name.clone()),
            );
        }
        _ => {
            let stash = &snap.snap.stashes[src];
            let selected = snap.snap.selected_stash.as_deref() == Some(stash.hash.as_str());
            let text = normalize_stash_message(&stash.message);
            let meta = match stash_branch(&stash.message) {
                Some(branch) => format!(
                    "{} | branch: {}",
                    format_date_pattern(&stash.date, "dd/MM/yyyy HH:mm"),
                    branch
                ),
                None => format_date_pattern(&stash.date, "dd/MM/yyyy HH:mm"),
            };
            row = row
                .bg(if selected {
                    theme::mix(theme.surface_1, theme.green, 0.16)
                } else {
                    theme::with_alpha(theme.surface_0, 0.0)
                })
                .child(icon("lucide/archive", 13.0, theme.text_muted))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .overflow_hidden()
                        .child(
                            div()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(11.0 * scale))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.text_secondary)
                                .child(text),
                        )
                        .child(
                            div()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(10.0 * scale))
                                .text_color(theme.text_muted)
                                .child(meta),
                        ),
                );
            let e = snap.entity.clone();
            let idx = stash.index;
            row = row.child(
                div()
                    .id(SharedString::from(format!("sidebar-drop-stash-{src}")))
                    .size(px(20.0))
                    .rounded_full()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme::tint(theme.red, 0.15)))
                    .on_click(move |_ev, _w, cx| {
                        cx.stop_propagation();
                        let _ = e.update(cx, |view, cx| view.drop_stash_flow(cx, idx));
                    })
                    .child(icon("lucide/trash-2", 12.0, theme.red)),
            );
        }
    }
    outer.child(row)
}
