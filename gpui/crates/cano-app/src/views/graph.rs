//! The commit graph (plan §5.9): a virtualized `uniform_list` of commits with a per-row lane canvas,
//! search (prebuilt haystacks), solo mode, lazy full-message popover, load-more paging and the Vue
//! keyboard model (arrows move the selection and load its details one request at a time).
//!
//! Deviations from the Vue graph, recorded in `docs/gpui-progress.md`: rows are uniformly 30px (the Vue
//! two-line 48px chip rows become single-line truncated chips, since `uniform_list` needs one height),
//! and the message popover docks at the bottom of the graph column instead of anchoring to the row.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::*;
use gpui::{
    App, Bounds, ClickEvent, Context, Div, Element, Entity, FocusHandle, Focusable, GlobalElementId, Hsla,
    IntoElement, KeyDownEvent, LayoutId, MouseButton, PathBuilder, Pixels, Render, ScrollStrategy, SharedString,
    Style, StyledText, TextRun, UniformListScrollHandle, Window, div, point, px, uniform_list,
};

use cano_core::git::log::CommitNode;
use cano_core::state::AppState as CoreState;

use crate::graph::format::{format_commit_date, format_date_pattern};
use crate::graph::geometry::{self, GraphEdge, ROW_H, Segment};
use crate::graph::palettes;
use crate::runtime;
use crate::state::feedback::{ConfirmAction, Feedback, PromptAction, PromptRequest, ToastKind};
use crate::state::repo::{PAGE_SIZE, RepoStore};
use crate::state::ui::UiSettings;
use crate::theme::{self, Theme};
use crate::ui::icon::icon;
use crate::ui::menu::{ContextMenu, MenuEntry, MenuHeader, MenuItem, MenuState, MenuTone};
use crate::ui::text_input::TextInput;
use crate::views::ops::{self, OpDeps};

pub struct GraphDeps {
    pub repos: Entity<RepoStore>,
    pub ui: Entity<UiSettings>,
    pub feedback: Entity<Feedback>,
    pub core: Arc<CoreState>,
    pub menu: Entity<ContextMenu>,
    pub terminals: Entity<crate::state::terminal::TerminalsStore>,
    pub graph_settings: Entity<crate::views::graph_settings::GraphSettingsModal>,
}

const AVATAR_COLORS: [u32; 8] = [0xFF4D6D, 0xFF8A3D, 0x58E06B, 0x22D3A7, 0x29A8FF, 0x6B7CFF, 0xA855F7, 0xE879F9];
const AUTHOR_MIN_W: f32 = 88.0;
const AUTHOR_MAX_W: f32 = 220.0;
const DATE_MIN_W: f32 = 76.0;
const DATE_MAX_W: f32 = 130.0;
const HASH_MIN_W: f32 = 48.0;

pub struct GraphView {
    repos: Entity<RepoStore>,
    ui: Entity<UiSettings>,
    feedback: Entity<Feedback>,
    core: Arc<CoreState>,
    menu: Entity<ContextMenu>,
    terminals: Entity<crate::state::terminal::TerminalsStore>,
    graph_settings: Entity<crate::views::graph_settings::GraphSettingsModal>,
    squash: Option<Entity<crate::views::squash::SquashModal>>,
    scroll: UniformListScrollHandle,
    focus_handle: FocusHandle,
    search_input: Entity<TextInput>,
    search_open: bool,
    expanded_hash: Option<String>,
    bodies: HashMap<String, String>,
    load_more_armed: bool,
    measure_cache: HashMap<String, f32>,
    last_measure_key: String,
}

impl GraphView {
    pub fn new(cx: &mut Context<Self>, deps: GraphDeps) -> GraphView {
        let search_input = cx.new(|cx| TextInput::new(cx, "Search commits…", String::new(), false));
        let repos = deps.repos.clone();
        cx.observe(&repos, |_, _, cx| cx.notify()).detach();
        GraphView {
            repos: deps.repos,
            ui: deps.ui,
            feedback: deps.feedback,
            core: deps.core,
            menu: deps.menu,
            terminals: deps.terminals,
            graph_settings: deps.graph_settings,
            squash: None,
            scroll: UniformListScrollHandle::default(),
            focus_handle: cx.focus_handle(),
            search_input,
            search_open: false,
            expanded_hash: None,
            bodies: HashMap::new(),
            load_more_armed: true,
            measure_cache: HashMap::new(),
            last_measure_key: String::new(),
        }
    }

    fn active_path(&self, cx: &Context<Self>) -> Option<String> {
        self.repos.read(cx).active_path()
    }

    /// Post-wire from `main` (the squash modal needs this graph entity).
    pub fn set_squash(&mut self, squash: Entity<crate::views::squash::SquashModal>) {
        self.squash = Some(squash);
    }

    fn ops(&self, cx: &Context<Self>) -> OpDeps {
        OpDeps {
            feedback: self.feedback.clone(),
            repos: self.repos.clone(),
            graph: cx.entity(),
        }
    }

    /// The commit context menu (CommitContextMenu.vue): checkout branches at the tip, detached
    /// checkout, create branch/tag, cherry-pick onto HEAD, revert, reset submenu, copy hash.
    /// Squash is Phase 7 (no item yet).
    pub fn open_commit_menu(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        commit: CommitNode,
        x: f32,
        y: f32,
    ) {
        let Some(repo) = self.active_path(cx) else { return };
        // Right-click selects the row too, as the Vue `openMenuAt` does.
        self.select_commit(commit.hash.clone(), cx);
        let entity = cx.entity();
        let hash = commit.hash.clone();
        let short = commit.short_hash.clone();
        let current = self
            .repos
            .read(cx)
            .active_tab()
            .map(|t| t.branch.clone())
            .unwrap_or_default();
        let mut entries: Vec<MenuEntry> = Vec::new();
        entries.push(MenuEntry::Label("Checkout".into()));
        let local_bases: Vec<String> = commit
            .refs
            .iter()
            .filter(|r| matches!(ref_kind(r), RefKind::Local | RefKind::Head))
            .map(|r| ref_label(r).to_string())
            .collect();
        for reference in &commit.refs {
            let name = ref_label(reference).to_string();
            match ref_kind(reference) {
                RefKind::Local | RefKind::Head => {
                    if name == current {
                        continue;
                    }
                    let e = entity.clone();
                    let repo_c = repo.clone();
                    let name_c = name.clone();
                    entries.push(MenuEntry::Item(MenuItem::new(
                        format!("Checkout {name}"),
                        "lucide/git-branch",
                        MenuTone::Green,
                        Rc::new(move |_w, cx| {
                            let _ = e.update(cx, |view, cx| {
                                let ops = view.ops(cx);
                                let ui = view.ui.clone();
                                ops::checkout_flow(cx, &ops, &ui, repo_c.clone(), name_c.clone(), false, name_c.clone());
                            });
                        }),
                    )));
                }
                RefKind::Remote => {
                    let base = ref_base(reference).to_string();
                    if local_bases.contains(&base) || base == current {
                        continue;
                    }
                    let e = entity.clone();
                    let repo_c = repo.clone();
                    let full = name.clone();
                    let base_c = base.clone();
                    entries.push(MenuEntry::Item(MenuItem::new(
                        format!("Checkout {base} (track {full})"),
                        "lucide/globe2",
                        MenuTone::Green,
                        Rc::new(move |_w, cx| {
                            let _ = e.update(cx, |view, cx| {
                                let ops = view.ops(cx);
                                let ui = view.ui.clone();
                                ops::checkout_flow(cx, &ops, &ui, repo_c.clone(), full.clone(), true, base_c.clone());
                            });
                        }),
                    )));
                }
                RefKind::Tag => {}
            }
        }
        {
            let e = entity.clone();
            let repo_c = repo.clone();
            let hash_c = hash.clone();
            let short_c = short.clone();
            entries.push(MenuEntry::Item(
                MenuItem::new(
                    format!("Checkout {short}"),
                    "lucide/corner-down-right",
                    MenuTone::Green,
                    Rc::new(move |_w, cx| {
                        let _ = e.update(cx, |view, cx| {
                            let ops = view.ops(cx);
                            let h = hash_c.clone();
                            let r = repo_c.clone();
                            let r_async = r.clone();
                            ops::run_git_op(
                                cx,
                                &ops,
                                r,
                                format!("Checked out {short_c}"),
                                ToastKind::Success,
                                false,
                                async move {
                                    cano_core::git::commits::checkout_commit(&r_async, &h)
                                        .await
                                        .map(|_| false)
                                },
                            );
                        });
                    }),
                )
                .hint("detached"),
            ));
        }
        entries.push(MenuEntry::Sep);
        entries.push(MenuEntry::Label("Create".into()));
        {
            let e = entity.clone();
            let repo_c = repo.clone();
            let hash_c = hash.clone();
            entries.push(MenuEntry::Item(MenuItem::new(
                "Create branch here…",
                "lucide/git-branch-plus",
                MenuTone::Green,
                Rc::new(move |_w, cx| {
                    let _ = e.update(cx, |view, cx| {
                        view.feedback.update(cx, |fb, _| {
                            fb.ask_prompt(PromptRequest {
                                label: "Create branch".into(),
                                initial: String::new(),
                                placeholder: "Branch name".into(),
                                confirm_label: "Create".into(),
                                action: PromptAction::CreateBranch {
                                    repo: repo_c.clone(),
                                    start: Some(hash_c.clone()),
                                },
                            });
                        });
                        cx.notify();
                    });
                }),
            )));
        }
        {
            let e = entity.clone();
            let repo_c = repo.clone();
            let hash_c = hash.clone();
            entries.push(MenuEntry::Item(MenuItem::new(
                "Create tag here…",
                "lucide/tag",
                MenuTone::Orange,
                Rc::new(move |_w, cx| {
                    let _ = e.update(cx, |view, cx| {
                        view.feedback.update(cx, |fb, _| {
                            fb.ask_prompt(PromptRequest {
                                label: "Create tag".into(),
                                initial: String::new(),
                                placeholder: "Tag name".into(),
                                confirm_label: "Create".into(),
                                action: PromptAction::CreateTag {
                                    repo: repo_c.clone(),
                                    hash: hash_c.clone(),
                                },
                            });
                        });
                        cx.notify();
                    });
                }),
            )));
        }
        entries.push(MenuEntry::Sep);
        entries.push(MenuEntry::Label("Apply".into()));
        {
            let e = entity.clone();
            let repo_c = repo.clone();
            let hash_c = hash.clone();
            let target = current.clone();
            let target_disabled = target.is_empty() || target == "HEAD (detached)";
            entries.push(MenuEntry::Item(
                MenuItem::new(
                    "Cherry-pick onto HEAD",
                    "lucide/cherry",
                    MenuTone::Pink,
                    Rc::new(move |_w, cx| {
                        let _ = e.update(cx, |view, cx| {
                            let ops = view.ops(cx);
                            ops::cherry_pick_flow(cx, &ops, repo_c.clone(), hash_c.clone(), target.clone());
                        });
                    }),
                )
                .disabled(target_disabled),
            ));
        }
        // Squash (Phase 7): shown when the selected commit is at least the
        // second row from HEAD in the loaded list; the plan validates the rest.
        let squash_count = self
            .filtered(cx)
            .iter()
            .position(|c| c.hash == hash)
            .map(|idx| idx + 1)
            .unwrap_or(0);
        if squash_count >= 2 {
            let e = entity.clone();
            let repo_c = repo.clone();
            let hash_c = hash.clone();
            entries.push(MenuEntry::Item(MenuItem::new(
                format!("Squash {squash_count} commits…"),
                "lucide/combine",
                MenuTone::Blue,
                Rc::new(move |window, cx| {
                    let _ = e.update(cx, |view, cx| {
                        if let Some(squash) = view.squash.clone() {
                            squash.update(cx, |m, cx| m.open(repo_c.clone(), hash_c.clone(), window, cx));
                        }
                    });
                }),
            )));
        }
        {
            let e = entity.clone();
            let repo_c = repo.clone();
            let hash_c = hash.clone();
            let short_c = short.clone();
            let subject = commit.subject.clone();
            entries.push(MenuEntry::Item(
                MenuItem::new(
                    "Revert this commit",
                    "lucide/undo-2",
                    MenuTone::Neutral,
                    Rc::new(move |_w, cx| {
                        let _ = e.update(cx, |view, cx| {
                            view.feedback.update(cx, |fb, cx| {
                                fb.ask_confirm(
                                    format!("Revert commit {short_c} — {subject}"),
                                    "Revert",
                                    ConfirmAction::RevertCommit {
                                        repo: repo_c.clone(),
                                        hash: hash_c.clone(),
                                        short: short_c.clone(),
                                    },
                                );
                                cx.notify();
                            });
                        });
                    }),
                )
                .hint("new commit"),
            ));
        }
        entries.push(MenuEntry::Sep);
        entries.push(MenuEntry::Label("Danger".into()));
        {
            let make_reset = |entity: &Entity<GraphView>, repo: &str, hash: &str, short: &str, mode: &'static str, label: &'static str, desc: &'static str, danger: bool| {
                let e = entity.clone();
                let repo_c = repo.to_string();
                let hash_c = hash.to_string();
                let short_c = short.to_string();
                let mut item = MenuItem::new(
                    label,
                    if danger { "lucide/trash-2" } else { "lucide/circle-check" },
                    if danger { MenuTone::Red } else { MenuTone::Orange },
                    Rc::new(move |_w, cx| {
                        let _ = e.update(cx, |view, cx| {
                            view.feedback.update(cx, |fb, cx| {
                                fb.ask_confirm(
                                    format!("Reset current branch to {short_c} ({mode})?"),
                                    if danger { "Reset hard" } else { "Reset" },
                                    ConfirmAction::ResetTo {
                                        repo: repo_c.clone(),
                                        hash: hash_c.clone(),
                                        short: short_c.clone(),
                                        mode: mode.to_string(),
                                    },
                                );
                                cx.notify();
                            });
                        });
                    }),
                )
                .desc(desc);
                if danger {
                    item = item.danger(true);
                }
                item
            };
            let sub = vec![
                MenuEntry::Item(make_reset(&entity, &repo, &hash, &short, "soft", "Soft", "Move the branch, keep all changes", false)),
                MenuEntry::Item(make_reset(&entity, &repo, &hash, &short, "hard", "Hard", "Move the branch, discard all changes", true)),
            ];
            entries.push(MenuEntry::Item(
                MenuItem::new(
                    "Reset current branch to here",
                    "lucide/rotate-ccw",
                    MenuTone::Orange,
                    Rc::new(|_w, _cx| {}),
                )
                .submenu(sub),
            ));
        }
        entries.push(MenuEntry::Sep);
        {
            let e = entity.clone();
            let hash_c = hash.clone();
            let short_c = short.clone();
            entries.push(MenuEntry::Item(
                MenuItem::new(
                    "Copy hash",
                    "lucide/copy",
                    MenuTone::Neutral,
                    Rc::new(move |_w, cx| {
                        let _ = e.update(cx, |view, cx| {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(hash_c.clone()));
                            view.feedback.update(cx, |fb, cx| {
                                fb.notify("Hash copied", Some(ToastKind::Success));
                                cx.notify();
                            });
                        });
                    }),
                )
                .hint(short_c),
            ));
        }

        self.menu.update(cx, |menu, cx| {
            menu.open(
                window,
                cx,
                MenuState::new(
                    x,
                    y,
                    Some(MenuHeader {
                        title: short,
                        subtitle: commit.subject.clone(),
                        icon: "lucide/git-commit-vertical",
                        tone: MenuTone::Pink,
                        mono: true,
                    }),
                    entries,
                ),
            )
        });
    }

    /// Loads the first log page for the active repo when it isn't loaded (or the repo changed).
    pub fn ensure_log_loaded(&mut self, cx: &mut Context<Self>) {
        let (path, for_path, loading, solo) = {
            let repos = self.repos.read(cx);
            (
                repos.active_path(),
                repos.graph.log_for_path.clone(),
                repos.graph.loading_log,
                repos.graph.solo_branch.clone(),
            )
        };
        let Some(path) = path else { return };
        if loading || for_path.as_deref() == Some(path.as_str()) {
            return;
        }
        self.repos.update(cx, |repos, _| {
            repos.reset_graph();
            repos.graph.loading_log = true;
        });
        self.spawn_log_load(path, solo, cx);
    }

    /// Reloads the first page (watcher `.git` events), keeping solo mode; `sameLog` dedupes unchanged logs.
    pub fn refresh_log(&mut self, cx: &mut Context<Self>) {
        let (path, loading, solo) = {
            let repos = self.repos.read(cx);
            (repos.active_path(), repos.graph.loading_log, repos.graph.solo_branch.clone())
        };
        let Some(path) = path else { return };
        if loading {
            return;
        }
        self.repos.update(cx, |repos, _| repos.graph.loading_log = true);
        self.spawn_log_load(path, solo, cx);
    }

    fn spawn_log_load(&self, path: String, solo: Option<String>, cx: &mut Context<Self>) {
        let rx = runtime::core_task(RepoStore::load_log_on_core(self.core.clone(), path.clone(), solo, PAGE_SIZE));
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                match result {
                    Ok(Ok(commits)) => {
                        let has_more = commits.len() >= PAGE_SIZE;
                        view.repos.update(cx, |repos, _| {
                            repos.apply_log_refresh(path.clone(), commits, has_more);
                        });
                    }
                    Ok(Err(e)) => {
                        view.repos.update(cx, |repos, _| repos.graph.loading_log = false);
                        // Only surface failures for the repo still on screen.
                        if view.active_path(cx).as_deref() == Some(path.as_str()) {
                            view.feedback.update(cx, |feedback, _| feedback.notify_error(e));
                        }
                    }
                    Err(_) => {
                        view.repos.update(cx, |repos, _| repos.graph.loading_log = false);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn load_more(&mut self, cx: &mut Context<Self>) {
        let (path, solo, offset, has_more, loading) = {
            let repos = self.repos.read(cx);
            (
                repos.active_path(),
                repos.graph.solo_branch.clone(),
                repos.graph.commits.len(),
                repos.graph.has_more,
                repos.graph.loading_log,
            )
        };
        let Some(path) = path else { return };
        if !has_more || loading || !self.load_more_armed {
            return;
        }
        self.load_more_armed = false;
        self.repos.update(cx, |repos, _| repos.graph.loading_log = true);
        let rx = runtime::core_task(RepoStore::load_log_page_on_core(path.clone(), solo, offset, PAGE_SIZE));
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                match result {
                    Ok(Ok(page)) => {
                        view.repos.update(cx, |repos, _| {
                            repos.append_log_page(page);
                        });
                    }
                    Ok(Err(e)) => {
                        view.repos.update(cx, |repos, _| repos.graph.loading_log = false);
                        if view.active_path(cx).as_deref() == Some(path.as_str()) {
                            view.feedback.update(cx, |feedback, _| feedback.notify_error(e));
                        }
                    }
                    Err(_) => {
                        view.repos.update(cx, |repos, _| repos.graph.loading_log = false);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_open = true;
        let handle = self.search_input.focus_handle(cx);
        window.focus(&handle, cx);
        cx.notify();
    }

    fn select_commit(&mut self, hash: String, cx: &mut Context<Self>) {
        self.repos.update(cx, |repos, _| repos.graph.selected_hash = Some(hash));
        self.drive_details(cx);
        cx.notify();
    }

    /// Selects and scrolls to a commit already in the loaded graph (Blame's "Show in graph");
    /// returns false when the commit is on an unloaded page (the caller warns, like App.vue).
    pub fn reveal_commit(&mut self, hash: &str, cx: &mut Context<Self>) -> bool {
        let idx = self.repos.read(cx).graph.commits.iter().position(|c| c.hash == hash);
        let Some(idx) = idx else { return false };
        self.select_commit(hash.to_string(), cx);
        self.scroll.scroll_to_item(idx, ScrollStrategy::Center);
        true
    }

    /// Commit-details loading: one request at a time; while one is in flight a new selection only
    /// waits, and the finished request moves straight on to whatever is selected then.
    fn drive_details(&mut self, cx: &mut Context<Self>) {
        let (selected, loading_for, cached) = {
            let repos = self.repos.read(cx);
            let selected = repos.graph.selected_hash.clone();
            let cached = selected.as_ref().is_some_and(|h| repos.details_cached(h).is_some());
            (selected, repos.graph.details_loading_for.clone(), cached)
        };
        let Some(selected) = selected else { return };
        if let Some(in_flight) = &loading_for {
            if in_flight != &selected {
                self.repos.update(cx, |repos, _| repos.graph.details_pending = Some(selected.clone()));
            }
            return;
        }
        if cached {
            return;
        }
        let Some(dir) = self.active_path(cx) else { return };
        let hash = selected.clone();
        self.repos.update(cx, |repos, _| repos.graph.details_loading_for = Some(hash.clone()));
        let task_hash = hash.clone();
        let rx = runtime::core_task(async move { cano_core::git::commits::commit_details(&dir, &task_hash).await });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                let still_selected = view.repos.read(cx).graph.selected_hash.as_deref() == Some(hash.as_str());
                view.repos.update(cx, |repos, cx| {
                    repos.graph.details_loading_for = None;
                    if let Ok(Ok(details)) = &result {
                        repos.cache_details(hash.clone(), details.clone());
                    }
                    // The Changes panel observes the store: without this its commit message box never sees the details land.
                    cx.notify();
                });
                if let Ok(Err(e)) = &result {
                    if still_selected {
                        view.feedback.update(cx, |feedback, _| feedback.notify_error(e.clone()));
                    }
                }
                cx.notify();
                view.drive_details(cx);
            });
        })
        .detach();
    }

    fn toggle_expanded(&mut self, hash: String, cx: &mut Context<Self>) {
        if self.expanded_hash.as_deref() == Some(hash.as_str()) {
            self.expanded_hash = None;
            cx.notify();
            return;
        }
        self.expanded_hash = Some(hash.clone());
        if !self.bodies.contains_key(&hash) {
            if let Some(dir) = self.active_path(cx) {
                let task_hash = hash.clone();
                let rx = runtime::core_task(async move { Ok(cano_core::git::log::get_commit_body(&dir, &task_hash).await) });
                cx.spawn(async move |this, cx| {
                    if let Ok(Ok(body)) = rx.await {
                        let _ = this.update(cx, |view, cx| {
                            view.bodies.insert(hash.clone(), body.unwrap_or_default());
                            cx.notify();
                        });
                    }
                })
                .detach();
            }
        }
        cx.notify();
    }

    fn filtered(&self, cx: &Context<Self>) -> Vec<CommitNode> {
        let query = self.search_input.read(cx).value().to_string();
        let repos = self.repos.read(cx);
        repos
            .filtered_indices(&query)
            .into_iter()
            .map(|idx| repos.graph.commits[idx].clone())
            .collect()
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.search_input.read(cx).is_focused(window) {
            if event.keystroke.key == "escape" {
                let input = self.search_input.clone();
                input.update(cx, |input, cx| input.set_value_programmatic("", cx));
                self.search_open = false;
                window.focus(&self.focus_handle.clone(), cx);
                cx.notify();
            }
            return;
        }
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        if modifiers.control || modifiers.platform || modifiers.alt {
            return;
        }
        // `t` toggles the full message (physical key, layout-independent enough in GPUI's key names).
        let is_t = key == "t" || event.keystroke.key_char.as_deref() == Some("t");
        let commits = self.filtered(cx);
        if commits.is_empty() {
            return;
        }
        let selected = self.repos.read(cx).graph.selected_hash.clone();
        let current = selected.and_then(|h| commits.iter().position(|c| c.hash == h)).map(|i| i as i64).unwrap_or(-1);
        // Shift+F10 / ContextMenu key opens the commit menu at the selected row (Vue keyboard model).
        if (key == "f10" && modifiers.shift) || key == "menu" || key == "contextmenu" {
            if current >= 0 {
                cx.stop_propagation();
                let commit = commits[current as usize].clone();
                let y = 56.0 + current as f32 * ROW_H;
                self.open_commit_menu(window, cx, commit, 16.0, y);
            }
            return;
        }
        if is_t && !matches!(key, "down" | "up" | "home" | "end" | "pageup" | "pagedown" | "enter" | "space") {
            if current < 0 {
                return;
            }
            let hash = commits[current as usize].hash.clone();
            self.toggle_expanded(hash, cx);
            return;
        }
        let page = ((window.viewport_size().height.as_f32() / ROW_H).floor() as i64).max(1);
        let last = commits.len() as i64 - 1;
        let (next, strategy) = match key {
            "down" => (if current < 0 { 0 } else { (current + 1).min(last) }, ScrollStrategy::Bottom),
            "up" => (if current < 0 { 0 } else { (current - 1).max(0) }, ScrollStrategy::Top),
            "home" => (0, ScrollStrategy::Top),
            "end" => (last, ScrollStrategy::Bottom),
            "pagedown" => ((current.max(0) + page).min(last), ScrollStrategy::Bottom),
            "pageup" => ((current.max(0) - page).max(0), ScrollStrategy::Top),
            "enter" | "space" => {
                if current < 0 {
                    return;
                }
                let hash = commits[current as usize].hash.clone();
                self.select_commit(hash, cx);
                return;
            }
            "escape" => {
                self.expanded_hash = None;
                cx.notify();
                return;
            }
            _ => return,
        };
        let hash = commits[next as usize].hash.clone();
        self.select_commit(hash, cx);
        self.scroll.scroll_to_item(next as usize, strategy);
    }

    fn measure(&mut self, window: &mut Window, text: &str, font: gpui::Font, size_px: f32) -> f32 {
        let key = format!("{}|{size_px}|{text}", font.family);
        if let Some(w) = self.measure_cache.get(&key) {
            return *w;
        }
        let run = TextRun { len: text.len(), font, color: gpui::black(), background_color: None, underline: None, strikethrough: None };
        let line = window.text_system().shape_line(SharedString::from(text.to_string()), px(size_px), &[run], None);
        let width = line.x_for_index(text.len()).as_f32().ceil();
        self.measure_cache.insert(key, width);
        width
    }
}

// ---- lane canvas (one painted element per row) ----

struct LaneRow {
    segments: Vec<(Segment, Hsla)>,
    width: f32,
}

impl Element for LaneRow {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<gpui::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = px(self.width).into();
        style.size.height = px(ROW_H).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        _cx: &mut App,
    ) {
        let origin = bounds.origin;
        let cy = ROW_H / 2.0;
        let pt = |x: f32, y: f32| point(origin.x + px(x), origin.y + px(y));
        for (segment, color) in &self.segments {
            let mut builder = PathBuilder::stroke(px(2.0));
            match segment {
                Segment::Vertical { x, y0, y1, .. } => {
                    builder.move_to(pt(*x, *y0));
                    builder.line_to(pt(*x, *y1));
                }
                Segment::TopCurve { from_x, to_x, .. } => {
                    builder.move_to(pt(*from_x, 0.0));
                    builder.cubic_bezier_to(pt(*to_x, cy), pt(*from_x, cy * 0.55), pt(*to_x, cy * 0.45));
                }
                Segment::BottomCurve { from_x, to_x, .. } => {
                    builder.move_to(pt(*from_x, cy));
                    let drop = ROW_H - cy;
                    builder.cubic_bezier_to(pt(*to_x, ROW_H), pt(*from_x, cy + drop * 0.45), pt(*to_x, ROW_H - drop * 0.45));
                }
                Segment::MergeOut { from_x, to_x, .. } => {
                    let dir = if to_x > from_x { 1.0 } else { -1.0 };
                    let bend_x = to_x - dir * 10.0;
                    builder.move_to(pt(*from_x, cy));
                    builder.line_to(pt(bend_x, cy));
                    builder.cubic_bezier_to(pt(*to_x, cy + 10.0), pt(*to_x, cy), pt(*to_x, cy));
                    builder.line_to(pt(*to_x, ROW_H));
                }
            }
            if let Ok(path) = builder.build() {
                window.paint_path(path, *color);
            }
        }
    }
}

// ---- ref chips / avatars (ports of GraphView.vue helpers) ----

#[derive(Clone, Copy, PartialEq, Eq)]
enum RefKind {
    Head,
    Local,
    Remote,
    Tag,
}

fn ref_kind(reference: &str) -> RefKind {
    if reference.starts_with("tag:") {
        RefKind::Tag
    } else if reference.starts_with("HEAD -> ") {
        RefKind::Head
    } else if reference.starts_with("remote:") {
        RefKind::Remote
    } else {
        RefKind::Local
    }
}

fn ref_label(reference: &str) -> &str {
    if let Some(rest) = reference.strip_prefix("tag:") {
        rest.trim()
    } else if let Some(rest) = reference.strip_prefix("HEAD -> ") {
        rest
    } else if let Some(rest) = reference.strip_prefix("remote:") {
        rest
    } else {
        reference
    }
}

fn ref_base(reference: &str) -> &str {
    let name = ref_label(reference);
    if ref_kind(reference) == RefKind::Remote {
        match name.find('/') {
            Some(slash) if slash > 0 => &name[slash + 1..],
            _ => name,
        }
    } else {
        name
    }
}

fn ref_group(kind: RefKind) -> u8 {
    match kind {
        RefKind::Tag => 0,
        _ => 2,
    }
}

fn sorted_refs(commit: &CommitNode) -> Vec<String> {
    let mut refs = commit.refs.clone();
    refs.sort_by(|a, b| {
        let (ka, kb) = (ref_kind(a), ref_kind(b));
        let (ga, gb) = (ref_group(ka), ref_group(kb));
        if ga != gb {
            return ga.cmp(&gb);
        }
        if ka == RefKind::Tag {
            return ref_label(a).cmp(ref_label(b));
        }
        let base = ref_base(a).cmp(ref_base(b));
        if base != std::cmp::Ordering::Equal {
            return base;
        }
        if ka != kb {
            if ka == RefKind::Remote || kb == RefKind::Remote {
                return if ka == RefKind::Remote { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater };
            }
            return if ka == RefKind::Head { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater };
        }
        ref_label(a).cmp(ref_label(b))
    });
    refs
}

/// WCAG luminance-based pick of the readable text colour on `packed` (GraphView's `contrastText`).
fn contrast_text(packed: u32) -> Hsla {
    fn channel(v: u32) -> f32 {
        let c = v as f32 / 255.0;
        if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    }
    fn luminance(r: u32, g: u32, b: u32) -> f32 {
        0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
    }
    fn ratio(a: f32, b: f32) -> f32 {
        let (hi, lo) = if a > b { (a, b) } else { (b, a) };
        (hi + 0.05) / (lo + 0.05)
    }
    let bg = luminance((packed >> 24) & 0xff, (packed >> 16) & 0xff, (packed >> 8) & 0xff);
    let dark = luminance(0x12, 0x2d, 0x2c);
    let light = luminance(0xf5, 0xf7, 0xfa);
    if ratio(bg, dark) >= ratio(bg, light) {
        theme::hsla(0x122d2cff)
    } else {
        theme::hsla(0xf5f7faff)
    }
}

fn hash_string(s: &str) -> u32 {
    let mut h: u32 = 0;
    for ch in s.chars() {
        h = h.wrapping_mul(31).wrapping_add(ch as u32);
    }
    h
}

/// Greedy avatar-colour assignment over the visible authors (GraphView's `avatarColor`):
/// hash-preferred slot, else the unused slot farthest from the used ones.
fn avatar_assignments(commits: &[CommitNode]) -> HashMap<String, usize> {
    let mut assigned: HashMap<String, usize> = HashMap::new();
    let mut used: Vec<usize> = Vec::new();
    for commit in commits {
        let name = if !commit.author.is_empty() { commit.author.clone() } else { commit.author_email.clone().unwrap_or_default() };
        if assigned.contains_key(&name) {
            continue;
        }
        let n = AVATAR_COLORS.len() as u32;
        let preferred = (hash_string(&name) % n) as usize;
        let selected = if !used.is_empty() && used.len() < AVATAR_COLORS.len() {
            let circular = |a: usize, b: usize| {
                let d = a.abs_diff(b);
                d.min(AVATAR_COLORS.len() - d)
            };
            (0..AVATAR_COLORS.len())
                .filter(|i| !used.contains(i))
                .max_by_key(|&i| {
                    let separation = used.iter().map(|u| circular(i, *u)).min().unwrap_or(0);
                    (separation, std::cmp::Reverse(circular(i, preferred)))
                })
                .unwrap_or(preferred)
        } else {
            preferred
        };
        assigned.insert(name, selected);
        if !used.contains(&selected) {
            used.push(selected);
        }
    }
    assigned
}

struct RowSnapshot {
    commits: Vec<CommitNode>,
    edges: Vec<GraphEdge>,
    palette: Vec<Hsla>,
    palette_packed: Vec<u32>,
    selected_hash: Option<String>,
    expanded_hash: Option<String>,
    graph_w: f32,
    author_w: Option<f32>,
    date_w: Option<f32>,
    hash_w: Option<f32>,
    date_pattern: String,
    query: String,
    avatars: HashMap<String, usize>,
    theme: Theme,
    scale: f32,
}

fn highlight_ranges(subject: &str, query: &str) -> Vec<(usize, usize)> {
    if query.is_empty() {
        return Vec::new();
    }
    let hay: Vec<char> = subject.chars().collect();
    let needle: Vec<char> = query.chars().collect();
    // Byte offset per char index.
    let mut byte_of: Vec<usize> = Vec::with_capacity(hay.len() + 1);
    let mut offset = 0;
    for ch in &hay {
        byte_of.push(offset);
        offset += ch.len_utf8();
    }
    byte_of.push(offset);
    let lower = |c: char| c.to_lowercase().next().unwrap_or(c);
    let mut ranges = Vec::new();
    let mut i = 0;
    while i + needle.len() <= hay.len() {
        if hay[i..i + needle.len()].iter().zip(&needle).all(|(a, b)| lower(*a) == lower(*b)) {
            ranges.push((byte_of[i], byte_of[i + needle.len()]));
            i += needle.len().max(1);
        } else {
            i += 1;
        }
    }
    ranges
}

fn subject_element(snapshot: &RowSnapshot, commit: &CommitNode, window: &mut Window) -> StyledText {
    let ranges = highlight_ranges(&commit.subject, &snapshot.query);
    if ranges.is_empty() {
        return StyledText::new(commit.subject.clone());
    }
    let style = window.text_style();
    let mut runs = Vec::new();
    let mut pos = 0usize;
    for (start, end) in ranges {
        if start > pos {
            runs.push(TextRun { len: start - pos, ..base_run(&style) });
        }
        let mut hit = base_run(&style);
        hit.background_color = Some(theme::tint(snapshot.theme.orange, 0.35));
        hit.len = end - start;
        runs.push(hit);
        pos = end;
    }
    if pos < commit.subject.len() {
        runs.push(TextRun { len: commit.subject.len() - pos, ..base_run(&style) });
    }
    StyledText::new(commit.subject.clone()).with_runs(runs)
}

fn base_run(style: &gpui::TextStyle) -> TextRun {
    TextRun {
        len: 0,
        font: style.font(),
        color: style.color,
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

fn ref_chip(snapshot: &RowSnapshot, commit: &CommitNode, reference: &str) -> gpui::Stateful<Div> {
    let theme = &snapshot.theme;
    let kind = ref_kind(reference);
    // HEAD solid + bold, local/tag tinted, remote outline only (components AGENTS.md).
    let (packed, color) = if kind == RefKind::Tag {
        (theme::tokens::DARK.orange, theme.orange)
    } else {
        let lane = commit.lane % snapshot.palette.len();
        (snapshot.palette_packed[lane], snapshot.palette[lane])
    };
    let on_color = contrast_text(packed);
    let (bg, border, fg) = match kind {
        RefKind::Head => (color, color, on_color),
        RefKind::Remote => (theme::with_alpha(color, 0.0), color, color),
        RefKind::Tag | RefKind::Local => (theme::tint(color, 0.18), color, color),
    };
    div()
        .id(SharedString::from(format!("chip-{}-{}", commit.hash, ref_label(reference))))
        .flex_none()
        .h(px(18.0))
        .px(px(6.0))
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .gap(px(3.0))
        .child(icon(
            match kind {
                RefKind::Head | RefKind::Local => "lucide/git-branch",
                RefKind::Remote => "lucide/globe2",
                RefKind::Tag => "lucide/tag",
            },
            9.0,
            fg,
        ))
        .child(div().text_size(px(11.0 * snapshot.scale)).text_color(fg).child(ref_label(reference).to_string()))
}

fn graph_row(
    snapshot: &RowSnapshot,
    entity: Entity<GraphView>,
    focus_handle: FocusHandle,
    idx: usize,
    window: &mut Window,
) -> gpui::Stateful<Div> {
    let theme = &snapshot.theme;
    let commit = &snapshot.commits[idx];
    let lane = commit.lane % snapshot.palette.len();
    let lane_color = snapshot.palette[lane];
    let geo = geometry::row_geometry(&snapshot.commits, &snapshot.edges, idx);
    let segments: Vec<(Segment, Hsla)> = geo
        .segments
        .iter()
        .map(|seg| {
            let color_lane = match seg {
                Segment::Vertical { color_lane, .. }
                | Segment::TopCurve { color_lane, .. }
                | Segment::BottomCurve { color_lane, .. }
                | Segment::MergeOut { color_lane, .. } => *color_lane,
            };
            (*seg, snapshot.palette[color_lane % snapshot.palette.len()])
        })
        .collect();
    let selected = snapshot.selected_hash.as_deref() == Some(commit.hash.as_str());
    let hash = commit.hash.clone();
    let toggle_hash = commit.hash.clone();
    let entity_for_toggle = entity.clone();

    let avatar_name = if !commit.author.is_empty() {
        commit.author.clone()
    } else {
        commit.author_email.clone().unwrap_or_default()
    };
    let avatar_color = theme::hsla(AVATAR_COLORS[snapshot.avatars.get(&avatar_name).copied().unwrap_or(0) % AVATAR_COLORS.len()] << 8 | 0xff);
    let initial = avatar_name.trim().chars().next().unwrap_or('?').to_ascii_uppercase().to_string();

    let mut lane_cell = div()
        .relative()
        .flex_none()
        .w(px(snapshot.graph_w))
        .h_full()
        .child(LaneRow { segments, width: snapshot.graph_w });
    if selected {
        lane_cell = lane_cell.child(
            div()
                .absolute()
                .left(px(geo.node_x - 14.0))
                .top(px(0.0))
                .size(px(28.0))
                .rounded_full()
                .border_2()
                .border_color(lane_color)
                .bg(theme.canvas),
        );
    }
    lane_cell = lane_cell.child(
        div()
            .absolute()
            .left(px(geo.node_x - 10.0))
            .top(px((ROW_H - 20.0) / 2.0))
            .size(px(20.0))
            .rounded_full()
            .bg(avatar_color)
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(11.0 * snapshot.scale))
            .text_color(contrast_text(AVATAR_COLORS[snapshot.avatars.get(&avatar_name).copied().unwrap_or(0) % AVATAR_COLORS.len()] << 8 | 0xff))
            .child(initial),
    );

    let chips: Vec<gpui::Stateful<Div>> = sorted_refs(commit).iter().map(|r| ref_chip(snapshot, commit, r)).collect();
    let has_body = commit.has_body == Some(true);
    let expanded = snapshot.expanded_hash.as_deref() == Some(commit.hash.as_str());

    let mut subject_row = div().flex_1().min_w_0().flex().items_center().gap(px(6.0)).overflow_hidden();
    if !chips.is_empty() {
        subject_row = subject_row.child(div().flex_none().flex().items_center().gap(px(3.0)).overflow_hidden().children(chips));
    }
    subject_row = subject_row.child(
        div()
            .flex_initial()
            .min_w(px(0.0))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_size(px(13.0 * snapshot.scale))
            .text_color(if selected { theme.text } else { theme.text_secondary })
            .child(subject_element(snapshot, commit, window)),
    );
    if has_body {
        subject_row = subject_row.child(
            div()
                .id(SharedString::from(format!("msg-toggle-{idx}")))
                .flex_none()
                .size(px(18.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |style| style.bg(theme.surface_hover))
                .on_click(move |_ev, window, cx| {
                    cx.stop_propagation();
                    let hash = toggle_hash.clone();
                    let _ = entity_for_toggle.update(cx, |view, cx| {
                        view.toggle_expanded(hash, cx);
                    });
                    let _ = window;
                })
                .child(icon(if expanded { "lucide/chevron-down" } else { "lucide/chevron-right" }, 13.0, theme.text_muted)),
        );
    }
    let menu_commit = commit.clone();
    let menu_entity = entity.clone();
    let row = div()
        .id(SharedString::from(format!("graph-row-{idx}")))
        .relative()
        .w_full()
        .h(px(ROW_H))
        .px(px(12.0))
        .flex()
        .items_center()
        .cursor_pointer()
        .border_b_1()
        .border_color(theme.line_soft)
        .on_click(move |_ev, window, cx| {
            let handle = focus_handle.clone();
            let _ = entity.update(cx, |view, cx| {
                view.select_commit(hash.clone(), cx);
            });
            window.focus(&handle, cx);
        })
        .on_mouse_down(MouseButton::Right, move |ev, window, cx| {
            let _ = menu_entity.update(cx, |view, cx| {
                view.open_commit_menu(window, cx, menu_commit.clone(), ev.position.x.as_f32(), ev.position.y.as_f32());
            });
        })
        .child(lane_cell);

    // Subject/author/date band: flush against the lane column, rounded right edge
    // (`.graph-row::after` in modern-ui.css).
    let mut band = div()
        .flex_1()
        .min_w_0()
        .h(px(ROW_H - 4.0))
        .mr(px(6.0))
        .rounded(px(6.0))
        .flex()
        .items_center()
        .gap(px(2.0))
        .bg(if selected {
            theme::tint(lane_color, 0.14)
        } else {
            theme::with_alpha(theme.surface_0, 0.0)
        })
        .hover(move |style| style.bg(theme::tint(lane_color, 0.14)))
        .child(subject_row);

    if let Some(w) = snapshot.author_w {
        band = band.child(
            div()
                .flex_none()
                .w(px(w))
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(px(13.0 * snapshot.scale))
                .text_color(theme.text_muted)
                .child(commit.author.clone()),
        );
    }
    if let Some(w) = snapshot.hash_w {
        band = band.child(
            div()
                .flex_none()
                .w(px(w))
                .flex()
                .justify_center()
                .overflow_hidden()
                .whitespace_nowrap()
                .font(theme.mono_font())
                .text_size(px(11.0 * snapshot.scale))
                .text_color(theme.text_muted)
                .child(commit.short_hash.clone()),
        );
    }
    if let Some(w) = snapshot.date_w {
        band = band.child(
            div()
                .flex_none()
                .w(px(w))
                .flex()
                .justify_center()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(px(11.0 * snapshot.scale))
                .text_color(theme.text_muted)
                .child(format_date_pattern(&commit.date, &snapshot.date_pattern)),
        );
    }
    row.child(band)
}

impl Render for GraphView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::active(cx);
        let ui_snap = self.ui.read(cx).clone();
        let scale = (ui_snap.font_size as f32 / 14.0) * (ui_snap.zoom as f32 / 100.0);
        let query = self.search_input.read(cx).value().to_string();

        let (commits_arc, solo, selected_hash, loading_log, has_more, active_path) = {
            let repos = self.repos.read(cx);
            (
                repos.graph.commits.clone(),
                repos.graph.solo_branch.clone(),
                repos.graph.selected_hash.clone(),
                repos.graph.loading_log,
                repos.graph.has_more,
                repos.active_path(),
            )
        };

        // Column widths are sized from the whole loaded log (not the filtered rows), like Vue.
        let measure_key = format!("{}:{}:{}", Arc::as_ptr(&commits_arc) as *const CommitNode as usize, commits_arc.len(), ui_snap.ui_font_family);
        if measure_key != self.last_measure_key {
            self.measure_cache.clear();
            self.last_measure_key = measure_key;
        }
        let ui_font = if ui_snap.ui_font_family.trim().is_empty() {
            theme.ui_font()
        } else {
            gpui::font(ui_snap.ui_font_family.trim())
        };
        // Electron keeps a 590px minimum row width and clips the author/hash/date columns in a narrow
        // center column (horizontal scroll); GPUI rows span the card, so hide those columns instead of
        // letting them collide with the subject.
        let graph_view_w = {
            let win_w = window.bounds().size.width.as_f32();
            let widths = crate::views::panel_layout::compute_panel_widths(win_w, ui_snap.sidebar_width, ui_snap.right_panel_width);
            let sidebar_w = if ui_snap.sidebar_mini { 64.0 } else { widths.sidebar };
            win_w - crate::views::panel_layout::PANEL_CHROME_WIDTH - sidebar_w - widths.right
        };
        let show_columns = graph_view_w >= 560.0;
        let author_w = if ui_snap.commit_columns.author && show_columns {
            let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
            let mut widest = 0.0f32;
            for commit in commits_arc.iter() {
                if seen.insert(commit.author.as_str()) {
                    widest = widest.max(self.measure(window, &commit.author, ui_font.clone(), 13.0 * scale));
                }
            }
            Some((widest + 8.0 * scale).clamp(AUTHOR_MIN_W * scale, AUTHOR_MAX_W * scale))
        } else {
            None
        };
        let date_pattern = if ui_snap.commit_date_format.trim().is_empty() {
            "dd/MM/yyyy HH:mm".to_string()
        } else {
            ui_snap.commit_date_format.clone()
        };
        let date_w = if ui_snap.commit_columns.date && show_columns {
            let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
            let mut widest = 0.0f32;
            for commit in commits_arc.iter() {
                let formatted = format_date_pattern(&commit.date, &date_pattern);
                if seen.insert(formatted.clone()) {
                    widest = widest.max(self.measure(window, &formatted, ui_font.clone(), 11.0 * scale));
                }
            }
            Some((widest + 8.0 * scale).clamp(DATE_MIN_W * scale, DATE_MAX_W * scale))
        } else {
            None
        };
        let hash_w = if ui_snap.commit_columns.hash && show_columns {
            let sample = commits_arc.first().map(|c| c.short_hash.clone()).unwrap_or_else(|| "abcdef12345".to_string());
            Some((self.measure(window, &sample, theme.mono_font(), 11.0 * scale) + 10.0 * scale).max(HASH_MIN_W * scale))
        } else {
            None
        };

        let filtered: Vec<CommitNode> = {
            let repos = self.repos.read(cx);
            repos
                .filtered_indices(&query)
                .into_iter()
                .map(|idx| repos.graph.commits[idx].clone())
                .collect()
        };
        let edges = geometry::build_edges(&filtered);
        let palette_packed: Vec<u32> = palettes::lane_palette_colors(&ui_snap.lane_palette).to_vec();
        let palette: Vec<Hsla> = palette_packed.iter().map(|p| theme::hsla(*p)).collect();
        let expanded_hash = self.expanded_hash.clone();
        let commit_counts = (filtered.len(), commits_arc.len());
        let snapshot = Rc::new(RowSnapshot {
            edges,
            avatars: avatar_assignments(&filtered),
            graph_w: geometry::graph_width(&filtered),
            commits: filtered,
            palette,
            palette_packed,
            selected_hash,
            expanded_hash: expanded_hash.clone(),
            author_w,
            date_w,
            hash_w,
            date_pattern,
            query: query.trim().to_lowercase(),
            theme,
            scale,
        });

        let entity = cx.entity();
        let focus_handle = self.focus_handle.clone();
        let count = snapshot.commits.len();
        let list_entity = entity.clone();
        let list_focus = focus_handle.clone();
        let list_snapshot = snapshot.clone();
        let list = uniform_list("commit-graph", count, move |range: Range<usize>, window, cx| {
            if has_more && range.end >= count.saturating_sub(10) && count > 0 {
                let entity2 = list_entity.clone();
                cx.spawn(async move |cx| {
                    let _ = entity2.update(cx, |view, cx| view.load_more(cx));
                })
                .detach();
            }
            range
                .map(|idx| graph_row(&list_snapshot, list_entity.clone(), list_focus.clone(), idx, window).into_any_element())
                .collect::<Vec<_>>()
        })
        .h_full()
        .w_full()
        .track_scroll(&self.scroll);

        let toolbar = self.render_toolbar(cx, &theme, scale, &solo, &query, commit_counts);
        let mut container = div()
            .relative()
            .flex_1()
            .min_h_0()
            .pt(px(6.0))
            .flex_col()
            .key_context("CommitGraph")
            .track_focus(&self.focus_handle.clone())
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(|view, _ev, window, _cx| {
                let handle = view.focus_handle.clone();
                window.focus(&handle, _cx);
            }))
            .child(list);

        if loading_log && snapshot.commits.is_empty() {
            container = container.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(13.0 * scale))
                    .text_color(theme.text_muted)
                    .child("Loading commits…".to_string()),
            );
        } else if snapshot.commits.is_empty() {
            container = container.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(13.0 * scale))
                    .text_color(theme.text_muted)
                    .child(if query.trim().is_empty() {
                        "No commits yet".to_string()
                    } else {
                        format!("No commits match \"{}\"", query.trim())
                    }),
            );
        }

        if let Some(hash) = &expanded_hash {
            if let Some(commit) = snapshot.commits.iter().find(|c| &c.hash == hash).cloned() {
                let body = self.bodies.get(hash).cloned();
                container = container.child(self.popover(cx, &theme, scale, &commit, body, &snapshot));
            }
        }
        let _ = active_path;

        div()
            .flex_1()
            .min_w_0()
            .w_full()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.canvas)
            .font(theme.ui_font())
            .text_size(px(13.0 * scale))
            .child(toolbar)
            .child(container)
    }
}

impl GraphView {
    fn render_toolbar(
        &self,
        cx: &mut Context<Self>,
        theme: &Theme,
        scale: f32,
        solo: &Option<String>,
        query: &str,
        (visible_count, total_count): (usize, usize),
    ) -> Div {
        let entity = cx.entity();
        let search_input_entity = self.search_input.clone();
        // "History  N commits" (or "V of N" while searching), as the Vue graph header.
        let count_label = if query.trim().is_empty() {
            format!("{total_count} commits")
        } else {
            format!("{visible_count} of {total_count} commits")
        };
        let mut bar = div()
            .h(px(38.0))
            .pl(px(14.0))
            .pr(px(8.0))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.0))
            .bg(theme::mix(theme.surface_1, theme.surface_0, 0.72))
            .border_b_1()
            .border_color(theme.line_soft)
            .child(
                div()
                    .text_size(px(13.0 * scale))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child("History"),
            )
            .child(div().text_size(px(12.0 * scale)).text_color(theme.text_muted).child(count_label));
        let mut search = div().flex().items_center();

        if self.search_open {
            let entity2 = entity.clone();
            search = search.child(
                div()
                    .w(px(220.0))
                    .h(px(28.0))
                    .px(px(12.0))
                    .rounded_full()
                    .bg(theme.surface_1)
                    .border_1()
                    .border_color(theme.line_soft)
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(px(12.0 * scale))
                    .text_color(theme.text)
                    .child(icon("lucide/search", 13.0, theme.text_muted))
                    .child(div().flex_1().min_w_0().h_full().child(self.search_input.clone()))
                    .child(
                        div()
                            .id("graph-search-clear")
                            .size(px(20.0))
                            .rounded_full()
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |style| style.bg(theme.surface_hover))
                            .on_click(move |_ev, window, cx| {
                                let search = search_input_entity.clone();
                                search.update(cx, |input, cx| input.set_value_programmatic("", cx));
                                let handle = search.focus_handle(cx);
                                window.focus(&handle, cx);
                                let _ = entity2.update(cx, |_view, cx| cx.notify());
                            })
                            .child(icon("lucide/x", 12.0, theme.text_muted)),
                    ),
            );
        } else {
            let entity_search_btn = entity.clone();
            search = search.child(
                div()
                    .id("graph-search-btn")
                    .group("graph-icon-btn")
                    .size(px(24.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme.surface_hover))
                    .on_click(move |_ev, window, cx| {
                        let _ = entity_search_btn.update(cx, |view, cx| {
                            view.search_open = true;
                            cx.notify();
                        });
                        let handle = search_input_entity.focus_handle(cx);
                        window.focus(&handle, cx);
                    })
                    .child(
                        icon("lucide/search", 14.0, theme.text_muted)
                            .group_hover("graph-icon-btn", move |style| style.text_color(theme.text)),
                    ),
            );
        }

        if let Some(branch) = solo {
            let entity2 = entity.clone();
            bar = bar.child(
                div()
                    .id("graph-solo-chip")
                    .h(px(24.0))
                    .px(px(8.0))
                    .rounded_full()
                    .bg(theme::tint(theme.teal, 0.15))
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_size(px(12.0 * scale))
                    .text_color(theme.teal)
                    .child(format!("Solo: {branch}"))
                    .child(
                        div()
                            .id("graph-solo-clear")
                            .size(px(18.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .on_click(move |_ev, _w, cx| {
                                let _ = entity2.update(cx, |view, cx| {
                                    view.repos.update(cx, |repos, _| repos.set_solo(None));
                                    view.refresh_log(cx);
                                });
                            })
                            .child(icon("lucide/x", 11.0, theme.teal)),
                    ),
            );
        }
        let _ = query;
        let entity_terminal = entity.clone();
        let entity_settings = entity.clone();
        let terminal_count = self
            .repos
            .read(cx)
            .active_path()
            .map(|path| self.terminals.read(cx).tab_count(&path))
            .unwrap_or(0);
        let live_color = if terminal_count > 0 { theme.green } else { theme.text_secondary };

        let settings_btn = div()
            .id("graph-settings-btn")
            .group("graph-icon-btn-2")
            .size(px(24.0))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |style| style.bg(theme.surface_hover))
            .on_click(move |_ev, window, cx| {
                let _ = entity_settings.update(cx, |view, cx| {
                    let modal = view.graph_settings.clone();
                    modal.update(cx, |m, cx| m.open(window, cx));
                    cx.notify();
                });
            })
            .child(
                icon("lucide/settings-2", 14.0, theme.text_muted)
                    .group_hover("graph-icon-btn-2", move |style| style.text_color(theme.text)),
            );
        let terminal_btn = div()
            .id("graph-terminal-btn")
            .group("graph-icon-btn-3")
            .size(px(24.0))
            .rounded_full()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |style| style.bg(theme.surface_hover))
            .on_click(move |_ev, window, cx| {
                let _ = entity_terminal.update(cx, |view, cx| {
                    let terminals = view.terminals.clone();
                    if let Some(repo) = view.active_path(cx) {
                        terminals.update(cx, |store, cx| store.toggle_plain(cx, window, &repo));
                    }
                    cx.notify();
                });
            })
            .child(
                icon("lucide/terminal", 14.0, live_color)
                    .when(terminal_count == 0, |svg| {
                        svg.group_hover("graph-icon-btn-3", move |style| style.text_color(theme.text))
                    }),
            )
            .when(terminal_count > 0, |btn| {
                btn.child(
                    div()
                        .absolute()
                        .right(px(-1.0))
                        .top(px(-2.0))
                        .px(px(3.0))
                        .rounded_full()
                        .bg(theme.surface_0)
                        .text_size(px(8.0))
                        .text_color(theme.green)
                        .child(terminal_count.to_string()),
                )
            });
        let actions = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(search)
            .child(settings_btn)
            .child(terminal_btn);
        bar.child(div().flex_1()).child(actions)
    }

    fn popover(&self, cx: &mut Context<Self>, theme: &Theme, scale: f32, commit: &CommitNode, body: Option<String>, snapshot: &RowSnapshot) -> Div {
        let lane = commit.lane % snapshot.palette.len();
        let lane_color = snapshot.palette[lane];
        let body_text = body.unwrap_or_default();
        let mut card = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .children(sorted_refs(commit).iter().map(|r| ref_chip(snapshot, commit, r)).collect::<Vec<_>>())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(14.0 * scale))
                            .text_color(theme.text)
                            .child(commit.subject.clone()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(12.0 * scale))
                    .text_color(theme.text_muted)
                    .child(
                        div()
                            .size(px(16.0))
                            .rounded_full()
                            .bg(lane_color)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(9.0 * scale))
                            .text_color(contrast_text(snapshot.palette_packed[lane]))
                            .child(commit.author.chars().next().unwrap_or('?').to_ascii_uppercase().to_string()),
                    )
                    .child(div().child(format!("{} · {}", commit.author, format_commit_date(&commit.date))))
                    .child(
                        div()
                            .id("popover-hash")
                            .px(px(6.0))
                            .py(px(1.0))
                            .rounded_full()
                            .bg(theme::tint(theme.yellow, 0.18))
                            .text_color(theme.yellow)
                            .font(theme.mono_font())
                            .cursor_pointer()
                            .child(commit.short_hash.clone()),
                    ),
            );
        if body_text.trim().is_empty() {
            card = card.child(div().text_size(px(12.0 * scale)).text_color(theme.text_muted).child("Loading message…".to_string()));
        } else {
            card = card.child(
                div()
                    .id("popover-body")
                    .max_h(px(180.0))
                    .overflow_y_scroll()
                    .p(px(10.0))
                    .rounded(px(8.0))
                    .bg(theme.surface_2)
                    .text_size(px(12.0 * scale))
                    .text_color(theme.text_secondary)
                    .flex()
                    .flex_col()
                    .children(
                        body_text
                            .lines()
                            .map(|line| div().child(if line.is_empty() { " ".to_string() } else { line.to_string() }).into_any_element())
                            .collect::<Vec<_>>(),
                    ),
            );
        }
        let message_text = if body_text.trim().is_empty() {
            commit.subject.clone()
        } else {
            format!("{}\n\n{}", commit.subject, body_text.trim())
        };
        let entity = cx.entity();
        card = card.child(
            div()
                .flex()
                .justify_end()
                .gap_2()
                .child(
                    div()
                        .id("popover-copy")
                        .h(px(26.0))
                        .px(px(12.0))
                        .rounded_full()
                        .bg(theme.surface_2)
                        .border_1()
                        .border_color(theme.line)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .text_size(px(12.0 * scale))
                        .text_color(theme.text)
                        .on_click(move |_ev, _w, cx| {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(message_text.clone()));
                            let _ = entity.update(cx, |view, cx| {
                                view.feedback.update(cx, |feedback, _| {
                                    feedback.notify("Message copied", Some(ToastKind::Success));
                                });
                                cx.notify();
                            });
                        })
                        .child("Copy message".to_string()),
                )
                .child(
                    div()
                        .id("popover-close")
                        .h(px(26.0))
                        .px(px(12.0))
                        .rounded_full()
                        .bg(theme.surface_2)
                        .border_1()
                        .border_color(theme.line)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .text_size(px(12.0 * scale))
                        .text_color(theme.text)
                        .on_click(cx.listener(|view, _ev: &ClickEvent, _w, cx| {
                            view.expanded_hash = None;
                            cx.notify();
                        }))
                        .child("Close".to_string()),
                ),
        );

        div()
            .absolute()
            .occlude()
            .left(px(8.0))
            .right(px(8.0))
            .bottom(px(8.0))
            .p(px(12.0))
            .rounded(px(theme.radius_card.max(8.0)))
            .bg(theme.surface_1)
            .border_1()
            .border_color(theme.line)
            .border_l_2()
            .border_color(lane_color)
            .child(card)
    }
}


