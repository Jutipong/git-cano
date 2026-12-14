//! Terminal store (mirror of `stores/terminal.ts`): per-repo tabs held in
//! memory only (never persisted), shells keyed by repo path so they survive
//! repo/workspace switches, panel `hidden`/`expanded` per repo, height reset
//! to 400px on every launch. The panel chrome renders from this entity
//! (`views::terminal_panel`); split panes are not ported yet (single pane
//! per tab — recorded deviation in `docs/gpui-progress.md`).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use gpui::prelude::*;
use gpui::{App, Context, Entity, Window};

use cano_core::terminal::Terminals as CoreTerminals;

use crate::state::feedback::Feedback;
use crate::state::repo::RepoStore;
use crate::state::ui::UiSettings;
use crate::views::terminal_view::{TerminalView, TerminalViewDeps};

#[derive(Clone)]
pub struct TerminalTab {
    pub id: String,
    pub number: u32,
    /// User rename (double-click / Alt+R); empty means derived.
    pub rename: Option<String>,
    /// OSC title from the running program (stored on the view, read live).
    pub shell: String,
}

pub struct RepoTerminals {
    pub tabs: Vec<TerminalTab>,
    pub active: Option<String>,
    pub hidden: bool,
    pub expanded: bool,
    pub next_number: u32,
}

impl Default for RepoTerminals {
    fn default() -> RepoTerminals {
        RepoTerminals {
            tabs: Vec::new(),
            active: None,
            hidden: true,
            expanded: false,
            next_number: 1,
        }
    }
}

pub struct TerminalsStore {
    pub core: Arc<CoreTerminals>,
    pub(crate) repos: Entity<RepoStore>,
    pub(crate) ui: Entity<UiSettings>,
    pub(crate) feedback: Entity<Feedback>,
    per_repo: HashMap<String, RepoTerminals>,
    pub views: HashMap<String, Entity<TerminalView>>,
    next_id: u64,
    /// Panel height in px (session-only, resets to 400 on launch).
    pub height: f32,
    /// Last window height seen by the panel render (splitter clamp).
    pub window_height: f32,
    pub(crate) dragging_splitter: bool,
    last_click: Option<(String, Instant)>,
}

pub struct TerminalsDeps {
    pub core: Arc<CoreTerminals>,
    pub repos: Entity<RepoStore>,
    pub ui: Entity<UiSettings>,
    pub feedback: Entity<Feedback>,
}

impl TerminalsStore {
    pub fn new(cx: &mut Context<Self>, deps: TerminalsDeps) -> TerminalsStore {
        let repos = deps.repos.clone();
        cx.observe(&repos, |_, _, cx| cx.notify()).detach();
        TerminalsStore {
            core: deps.core,
            repos: deps.repos,
            ui: deps.ui,
            feedback: deps.feedback,
            per_repo: HashMap::new(),
            views: HashMap::new(),
            next_id: 1,
            height: 400.0,
            window_height: 900.0,
            dragging_splitter: false,
            last_click: None,
        }
    }

    pub fn active_repo(&self, cx: &App) -> Option<String> {
        self.repos.read(cx).active_path()
    }

    fn state(&mut self, repo: &str) -> &mut RepoTerminals {
        self.per_repo.entry(repo.to_string()).or_default()
    }

    pub fn peek(&self, repo: &str) -> Option<&RepoTerminals> {
        self.per_repo.get(repo)
    }

    pub fn tab_count(&self, repo: &str) -> usize {
        self.per_repo.get(repo).map(|s| s.tabs.len()).unwrap_or(0)
    }

    pub fn active_tab_id(&self, repo: &str) -> Option<String> {
        self.per_repo.get(repo).and_then(|s| s.active.clone())
    }

    /// True when the panel should be on screen for this repo.
    pub fn panel_visible(&self, repo: &str) -> bool {
        self.per_repo.get(repo).is_some_and(|s| !s.hidden && !s.tabs.is_empty())
    }

    pub fn panel_expanded(&self, repo: &str) -> bool {
        self.per_repo.get(repo).is_some_and(|s| s.expanded)
    }

    /// Whether the keyboard is inside a terminal panel (any repo's active view).
    pub fn terminal_focused(&self, window: &Window, cx: &App) -> Option<(String, String)> {
        for (repo, state) in &self.per_repo {
            let Some(active) = &state.active else { continue };
            if let Some(view) = self.views.get(active)
                && view.read(cx).is_focused(window)
            {
                return Some((repo.clone(), active.clone()));
            }
        }
        None
    }

    fn ensure_view(&mut self, cx: &mut Context<Self>, id: &str, repo: &str) {
        if self.views.contains_key(id) {
            return;
        }
        let shell = self.ui.read(cx).terminal_shell.clone();
        let entity = cx.new(|cx| {
            TerminalView::new(
                cx,
                TerminalViewDeps {
                    terminals: self.core.clone(),
                    id: id.to_string(),
                    repo: repo.to_string(),
                    shell,
                    ui: self.ui.clone(),
                },
            )
        });
        let view_id = id.to_string();
        let view_repo = repo.to_string();
        cx.observe(&entity, move |store, view_entity, cx| {
            // A shell that exits by itself drops its tab silently (no confirm).
            if view_entity.read(cx).exited() {
                store.remove_tab_silent(&view_repo, &view_id, cx);
            }
            cx.notify();
        })
        .detach();
        self.views.insert(id.to_string(), entity);
    }

    fn remove_tab_silent(&mut self, repo: &str, id: &str, cx: &mut Context<Self>) {
        let Some(state) = self.per_repo.get_mut(repo) else { return };
        if !state.tabs.iter().any(|t| t.id == id) {
            return;
        }
        let pos = state.tabs.iter().position(|t| t.id == id).unwrap();
        state.tabs.remove(pos);
        if state.active.as_deref() == Some(id) {
            state.active = state
                .tabs
                .get(pos.min(state.tabs.len().saturating_sub(1)))
                .map(|t| t.id.clone())
                .or_else(|| state.tabs.last().map(|t| t.id.clone()));
        }
        self.views.remove(id);
        self.core.dispose(id);
        cx.notify();
    }

    /// Creates a tab (respecting the per-repo cap), activates it, shows the
    /// panel and focuses the shell. Returns the new id.
    pub fn create_tab(&mut self, cx: &mut Context<Self>, window: &mut Window, repo: &str) -> Option<String> {
        let cap = self.ui.read(cx).terminal_max_tabs.max(1) as usize;
        if self.tab_count(repo) >= cap {
            return None;
        }
        let id = format!("t{}", self.next_id);
        self.next_id += 1;
        let shell_label = cano_core::terminal::shell_label(&self.ui.read(cx).terminal_shell.clone());
        let state = self.state(repo);
        let number = state.next_number;
        state.next_number += 1;
        state.tabs.push(TerminalTab {
            id: id.clone(),
            number,
            rename: None,
            shell: shell_label,
        });
        state.active = Some(id.clone());
        state.hidden = false;
        self.ensure_view(cx, &id, repo);
        self.focus_view(&id, window, cx);
        cx.notify();
        Some(id)
    }

    pub fn activate(&mut self, cx: &mut Context<Self>, window: &mut Window, repo: &str, id: &str) {
        let state = self.state(repo);
        if state.tabs.iter().any(|t| t.id == id) {
            state.active = Some(id.to_string());
            state.hidden = false;
            self.ensure_view(cx, id, repo);
            self.focus_view(id, window, cx);
            cx.notify();
        }
    }

    pub fn focus_view(&self, id: &str, window: &mut Window, cx: &mut App) {
        if let Some(view) = self.views.get(id) {
            let view = view.clone();
            view.update(cx, |view, cx| view.focus(window, cx));
        }
    }

    pub fn focus_active(&self, repo: &str, window: &mut Window, cx: &mut App) {
        if let Some(id) = self.active_tab_id(repo) {
            self.focus_view(&id, window, cx);
        }
    }

    pub fn cycle(&mut self, cx: &mut Context<Self>, window: &mut Window, repo: &str, delta: i32) {
        let Some(state) = self.per_repo.get(repo) else { return };
        if state.tabs.is_empty() {
            return;
        }
        let current = state
            .active
            .as_ref()
            .and_then(|a| state.tabs.iter().position(|t| &t.id == a))
            .unwrap_or(0);
        let len = state.tabs.len() as i32;
        let next = (current as i32 + delta).rem_euclid(len) as usize;
        let id = state.tabs[next].id.clone();
        self.activate(cx, window, repo, &id);
    }

    /// Kills one tab's shell and removes it (the ✕ / Ctrl+W path, behind confirm).
    /// Focus return is the caller's job (it owns the Window).
    pub fn kill_tab(&mut self, cx: &mut Context<Self>, repo: &str, id: &str) {
        self.remove_tab_silent(repo, id, cx);
    }

    /// Kills every shell of one repo (panel ✕ behind confirm).
    pub fn kill_repo(&mut self, cx: &mut Context<Self>, repo: &str) {
        let ids: Vec<String> = self
            .per_repo
            .get(repo)
            .map(|s| s.tabs.iter().map(|t| t.id.clone()).collect())
            .unwrap_or_default();
        for id in &ids {
            self.views.remove(id);
        }
        self.core.dispose_repo(repo);
        let state = self.state(repo);
        state.tabs.clear();
        state.active = None;
        state.hidden = true;
        state.expanded = false;
        cx.notify();
    }

    /// Kills every shell in the app (palette-only, behind confirm).
    pub fn kill_all(&mut self, cx: &mut Context<Self>) {
        self.views.clear();
        self.core.dispose_all();
        for state in self.per_repo.values_mut() {
            state.tabs.clear();
            state.active = None;
            state.hidden = true;
            state.expanded = false;
        }
        cx.notify();
    }

    /// The `Ctrl+`` gesture: spawn when empty, focus when visible-but-unfocused,
    /// hide when the keyboard is already inside, show+focus when hidden.
    pub fn toggle(&mut self, cx: &mut Context<Self>, window: &mut Window, repo: &str) {
        let focused_here = matches!(self.terminal_focused(window, cx), Some((r, _)) if r == repo);
        let visible = self.panel_visible(repo);
        if self.tab_count(repo) == 0 {
            self.create_tab(cx, window, repo);
            return;
        }
        let state = self.state(repo);
        if visible && focused_here {
            state.hidden = true;
        } else {
            state.hidden = false;
            if state.active.is_none() {
                state.active = state.tabs.first().map(|t| t.id.clone());
            }
        }
        let active = state.active.clone();
        if let Some(id) = active {
            self.ensure_view(cx, &id, repo);
            if !self.per_repo.get(repo).is_some_and(|s| s.hidden) {
                self.focus_view(&id, window, cx);
            }
        }
        cx.notify();
    }

    /// Plain show/hide toggle (toolbar button and palette entry).
    pub fn toggle_plain(&mut self, cx: &mut Context<Self>, window: &mut Window, repo: &str) {
        if self.tab_count(repo) == 0 {
            self.create_tab(cx, window, repo);
            return;
        }
        let state = self.state(repo);
        state.hidden = !state.hidden;
        let now_visible = !state.hidden;
        let active = state.active.clone().or_else(|| state.tabs.first().map(|t| t.id.clone()));
        if now_visible {
            if let Some(id) = &active {
                state.active = Some(id.clone());
                self.ensure_view(cx, id, repo);
                self.focus_view(id, window, cx);
            }
        }
        cx.notify();
    }

    pub fn toggle_expanded(&mut self, cx: &mut Context<Self>, window: &mut Window, repo: &str) {
        let state = self.state(repo);
        if state.tabs.is_empty() {
            return;
        }
        state.expanded = !state.expanded;
        state.hidden = false;
        let active = state.active.clone().or_else(|| state.tabs.first().map(|t| t.id.clone()));
        if let Some(id) = &active {
            state.active = Some(id.clone());
            self.ensure_view(cx, id, repo);
            self.focus_view(id, window, cx);
        }
        cx.notify();
    }

    pub fn hide(&mut self, cx: &mut Context<Self>, repo: &str) {
        // Hiding never kills and never resets expanded (Vue hideTerminals rule).
        self.state(repo).hidden = true;
        cx.notify();
    }

    pub fn rename(&mut self, cx: &mut Context<Self>, repo: &str, id: &str, value: &str) {
        if let Some(state) = self.per_repo.get_mut(repo)
            && let Some(tab) = state.tabs.iter_mut().find(|t| t.id == id)
        {
            let value = value.trim();
            tab.rename = if value.is_empty() { None } else { Some(value.to_string()) };
        }
        cx.notify();
    }

    /// Derived tab label: rename → program title (cleaned) → `<shell> <number>`.
    pub fn tab_label(&self, tab: &TerminalTab, cx: &App) -> String {
        if let Some(rename) = &tab.rename
            && !rename.is_empty()
        {
            return rename.clone();
        }
        if let Some(view) = self.views.get(&tab.id)
            && let Some(title) = view.read(cx).title()
        {
            let cleaned = clean_terminal_title(title, &tab.shell);
            if !cleaned.is_empty() {
                return cleaned;
            }
        }
        format!("{} {}", tab.shell, tab.number)
    }

    pub fn is_double_click(&mut self, id: &str) -> bool {
        let now = Instant::now();
        let is_double = matches!(self.last_click, Some((ref last, at)) if last == id && now.duration_since(at) < std::time::Duration::from_millis(450));
        self.last_click = Some((id.to_string(), now));
        is_double
    }

    pub fn view(&self, id: &str) -> Option<Entity<TerminalView>> {
        self.views.get(id).cloned()
    }
}

/// Drops spinner glyphs and the shell's own exe-path title (`terminalTabs.ts`).
pub fn clean_terminal_title(raw: &str, shell_label: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !('\u{2800}'..='\u{28FF}').contains(c))
        .collect::<String>()
        .trim()
        .to_string();
    if cleaned.is_empty() {
        return cleaned;
    }
    let lower = cleaned.to_lowercase();
    if lower == shell_label || lower.contains(".exe") || lower.contains('/') && lower.contains(&shell_label.to_lowercase()) {
        // A plain shell titles itself with its exe path — not a program title.
        if lower == shell_label || lower.ends_with(".exe") {
            return String::new();
        }
    }
    cleaned
}
