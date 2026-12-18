//! Reflog modal (`ReflogModal.vue`): the HEAD reflog (200 entries) grouped by
//! day with All/Commits/Checkouts/Resets & rebases filters. Restore per row
//! (mixed reset behind confirm; blocked while the worktree is dirty). The
//! first entry is the current HEAD and has no Restore.

use gpui::prelude::*;
use gpui::{
    Context, Entity, FocusHandle, IntoElement, Render, SharedString, Window, div, px,
};

use crate::runtime;
use crate::state::feedback::{ConfirmAction, Feedback};
use crate::state::repo::RepoStore;
use crate::state::ui::UiSettings;
use crate::theme::{self};
use crate::ui::icon::icon;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReflogFilter {
    All,
    Commits,
    Checkouts,
    Resets,
}

impl ReflogFilter {
    fn label(self) -> &'static str {
        match self {
            ReflogFilter::All => "All",
            ReflogFilter::Commits => "Commits",
            ReflogFilter::Checkouts => "Checkouts",
            ReflogFilter::Resets => "Resets & rebases",
        }
    }

    fn matches(self, action: &str) -> bool {
        let a = action.to_lowercase();
        match self {
            ReflogFilter::All => true,
            ReflogFilter::Commits => a.contains("commit"),
            ReflogFilter::Checkouts => a.starts_with("checkout"),
            ReflogFilter::Resets => a.contains("reset") || a.contains("rebase"),
        }
    }
}

pub struct ReflogDeps {
    pub repos: Entity<RepoStore>,
    pub ui: Entity<UiSettings>,
    pub feedback: Entity<Feedback>,
}

pub struct ReflogModal {
    repos: Entity<RepoStore>,
    ui: Entity<UiSettings>,
    feedback: Entity<Feedback>,
    open: bool,
    repo: Option<String>,
    entries: Vec<cano_core::git::log::ReflogEntry>,
    loading: bool,
    load_seq: u64,
    filter: ReflogFilter,
    focus_handle: FocusHandle,
}

impl ReflogModal {
    pub fn new(cx: &mut Context<Self>, deps: ReflogDeps) -> ReflogModal {
        ReflogModal {
            repos: deps.repos,
            ui: deps.ui,
            feedback: deps.feedback,
            open: false,
            repo: None,
            entries: Vec::new(),
            loading: false,
            load_seq: 0,
            filter: ReflogFilter::All,
            focus_handle: cx.focus_handle(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(repo) = self.repos.read(cx).active_path() else { return };
        self.open = true;
        self.repo = Some(repo.clone());
        self.filter = ReflogFilter::All;
        self.loading = true;
        self.load_seq += 1;
        let seq = self.load_seq;
        let rx = runtime::core_task(async move {
            Ok::<_, String>(cano_core::git::log::list_reflog(&repo, Some(200)).await)
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                if view.load_seq != seq {
                    return;
                }
                view.loading = false;
                if let Ok(Ok(entries)) = result {
                    view.entries = entries;
                }
                cx.notify();
            });
        })
        .detach();
        let handle = self.focus_handle.clone();
        window.focus(&handle, cx);
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.open = false;
        cx.notify();
    }

    fn restore(&mut self, cx: &mut Context<Self>, entry: &cano_core::git::log::ReflogEntry) {
        let Some(repo) = self.repo.clone() else { return };
        let dirty = self
            .repos
            .read(cx)
            .tabs
            .iter()
            .find(|t| t.path == repo)
            .and_then(|t| t.status.clone())
            .map(|s| !s.files.is_empty())
            .unwrap_or(false);
        if dirty {
            self.feedback.update(cx, |fb, cx| {
                fb.notify_error("Commit or stash your changes before restoring");
                cx.notify();
            });
            cx.notify();
            return;
        }
        let short = if entry.short_hash.is_empty() {
            entry.hash.chars().take(7).collect::<String>()
        } else {
            entry.short_hash.clone()
        };
        self.feedback.update(cx, |fb, cx| {
            fb.ask_confirm(
                format!("Restore HEAD to {short} ({}: {})? This moves the current branch (mixed reset).", entry.action, entry.message),
                "Restore",
                ConfirmAction::ResetTo {
                    repo: repo.clone(),
                    hash: entry.hash.clone(),
                    short,
                    mode: "mixed".to_string(),
                },
            );
            cx.notify();
        });
    }
}

fn action_icon(action: &str) -> &'static str {
    let a = action.to_lowercase();
    if a.starts_with("checkout") {
        "lucide/corner-down-right"
    } else if a.contains("reset") {
        "lucide/rotate-ccw"
    } else if a.contains("rebase") {
        "lucide/git-branch"
    } else if a.contains("commit") {
        "lucide/git-commit-vertical"
    } else {
        "lucide/history"
    }
}

/// `HH:MM:SS` → `h:MM AM/PM` (Electron `formatCommitDate` in the reflog time column).
fn format_reflog_time(raw: &str) -> String {
    let mut parts = raw.split(':');
    let (Some(h), Some(m)) = (parts.next(), parts.next()) else {
        return raw.to_string();
    };
    let (Ok(h24), Ok(min)) = (h.parse::<u32>(), m.parse::<u32>()) else {
        return raw.to_string();
    };
    let suffix = if h24 < 12 { "AM" } else { "PM" };
    let h12 = match h24 % 12 {
        0 => 12,
        n => n,
    };
    format!("{h12}:{min:02} {suffix}")
}

impl Render for ReflogModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            return div().into_any_element();
        }
        let theme = theme::active(cx);
        let ui = self.ui.read(cx).clone();
        let scale = (ui.font_size as f32 / 14.0) * (ui.zoom as f32 / 100.0);
        let dirty = self
            .repos
            .read(cx)
            .active_tab()
            .and_then(|t| t.status.as_ref())
            .is_some_and(|s| !s.files.is_empty());

        // Filter chips.
        let mut filters = div().flex().items_center().gap(px(3.0)).p(px(2.0)).rounded_full().border_1().border_color(theme.line_soft).bg(theme::tint(theme.surface_hover, 0.45));
        for filter in [ReflogFilter::All, ReflogFilter::Commits, ReflogFilter::Checkouts, ReflogFilter::Resets] {
            let active = filter == self.filter;
            filters = filters.child(
                div()
                    .id(SharedString::from(format!("reflog-filter-{}", filter.label().to_lowercase().replace(' ', "-"))))
                    .h(px(24.0))
                    .px(px(10.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .when(active, |b| b.bg(theme::tint(theme.green, 0.14)).font_weight(gpui::FontWeight::SEMIBOLD))
                    .when(!active, |b| b.hover(move |style| style.text_color(theme.text)))
                    .text_size(px(12.0 * scale))
                    .text_color(if active { theme.green } else { theme.text_muted })
                    .on_click(cx.listener(move |view, _ev: &gpui::ClickEvent, _w, cx| {
                        view.filter = filter;
                        cx.notify();
                    }))
                    .child(filter.label().to_string()),
            );
        }

        // Grouped entry rows.
        let mut list = div()
            .id("reflog-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .px(px(10.0))
            .pt(px(6.0))
            .pb(px(16.0));
        if self.loading && self.entries.is_empty() {
            list = list.child(
                div()
                    .px(px(12.0))
                    .py(px(8.0))
                    .text_size(px(12.0 * scale))
                    .text_color(theme.text_muted)
                    .child("Loading reflog…".to_string()),
            );
        }
        let mut last_day: Option<String> = None;
        let mut visible_count = 0usize;
        for entry in self.entries.iter().filter(|e| self.filter.matches(&e.action)) {
            visible_count += 1;
            let day: String = entry.date.chars().take(10).collect();
            if last_day.as_deref() != Some(day.as_str()) {
                let day_label = chrono::NaiveDate::parse_from_str(&day, "%Y-%m-%d")
                    .map(|d| d.format("%A").to_string().to_uppercase())
                    .unwrap_or_else(|_| day.clone());
                list = list.child(
                    div()
                        .px(px(10.0))
                        .pt(px(10.0))
                        .pb(px(4.0))
                        .text_size(px(10.0 * scale))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme.text_muted)
                        .child(day_label),
                );
                last_day = Some(day);
            }
            let is_current = entry.index == 0;
            let icon_name = action_icon(&entry.action);
            let lower = entry.action.to_lowercase();
            let icon_color = if lower.starts_with("commit") {
                theme.green
            } else if lower.starts_with("checkout") {
                theme.blue
            } else if lower.contains("reset") {
                theme.orange
            } else if lower.contains("rebase") {
                theme.purple
            } else if lower.contains("merge") {
                theme.pink
            } else if lower.contains("cherry") {
                theme.red
            } else if lower.contains("branch") {
                theme.teal
            } else {
                theme.text_muted
            };
            let short = if entry.short_hash.is_empty() {
                entry.hash.chars().take(7).collect::<String>()
            } else {
                entry.short_hash.clone()
            };
            let raw_time: String = entry.date.chars().skip(11).take(8).collect();
            let time = format_reflog_time(&raw_time);
            let entry_clone = entry.clone();
            let action_clean = entry.action.trim_end_matches(':').trim();
            let mut action_chars = action_clean.chars();
            let action_label = match action_chars.next() {
                Some(first) => {
                    first.to_uppercase().collect::<String>() + action_chars.as_str()
                }
                None => "Update".to_string(),
            };
            let message = if entry.message.is_empty() {
                "-".to_string()
            } else {
                entry.message.clone()
            };
            list = list.child(
                div()
                    .id(SharedString::from(format!("reflog-row-{}", entry.index)))
                    .h(px(40.0))
                    .w_full()
                    .px(px(7.0))
                    .pl(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .rounded_full()
                    .hover(move |style| style.bg(theme.surface_3))
                    .child(
                        div()
                            .size(px(24.0))
                            .flex_none()
                            .rounded_full()
                            .bg(theme::tint(icon_color, 0.14))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(icon_name, 12.0, icon_color)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .text_size(px(12.0 * scale))
                            .child(
                                div()
                                    .flex_none()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(icon_color)
                                    .child(action_label),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_color(theme.text)
                                    .child(message),
                            ),
                    )
                    .child(
                        div()
                            .flex_none()
                            .font(theme.mono_font())
                            .text_size(px(11.0 * scale))
                            .text_color(theme.text_muted)
                            .child(short),
                    )
                    .child(
                        div()
                            .flex_none()
                            .w(px(72.0))
                            .text_right()
                            .text_size(px(11.0 * scale))
                            .text_color(theme.text_muted)
                            .child(time),
                    )
                    .child(if is_current {
                        div()
                            .w(px(84.0))
                            .flex_none()
                            .py(px(3.0))
                            .rounded_full()
                            .bg(theme::tint(theme.green, 0.14))
                            .text_size(px(11.0 * scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.green)
                            .text_center()
                            .child("current".to_string())
                            .into_any_element()
                    } else {
                        div()
                            .id(SharedString::from(format!("reflog-restore-{}", entry.index)))
                            .w(px(84.0))
                            .h(px(26.0))
                            .flex_none()
                            .rounded_full()
                            .border_1()
                            .border_color(theme.teal_dark)
                            .bg(theme.teal_dark)
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(5.0))
                            .when(dirty, |b| b.opacity(0.55))
                            .when(!dirty, |b| {
                                b.cursor_pointer()
                                    .hover(move |style| style.bg(theme.teal).border_color(theme.teal))
                                    .on_click(cx.listener(move |view, _ev: &gpui::ClickEvent, _w, cx| {
                                        view.restore(cx, &entry_clone);
                                    }))
                            })
                            .text_size(px(11.0 * scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme::hsla(crate::theme::tokens::scale::ON_ACCENT))
                            .child(icon("lucide/rotate-ccw", 11.0, theme::hsla(crate::theme::tokens::scale::ON_ACCENT)))
                            .child("Restore".to_string())
                            .into_any_element()
                    }),
            );
        }
        if visible_count == 0 && !self.loading {
            list = list.child(
                div()
                    .px(px(12.0))
                    .py(px(8.0))
                    .text_size(px(12.0 * scale))
                    .text_color(theme.text_muted)
                    .child("No reflog entries match this filter.".to_string()),
            );
        }

        let header = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(15.0))
            .py(px(12.0))
            .flex_none()
            .child(
                div()
                    .size(px(28.0))
                    .flex_none()
                    .rounded_full()
                    .bg(theme::tint(theme.blue, 0.16))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon("lucide/history", 15.0, theme.blue)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(15.0 * scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child("Reflog".to_string()),
                    )
                    .child(
                        div()
                            .text_size(px(11.0 * scale))
                            .text_color(theme.text_muted)
                            .child("Where HEAD has been - restore any point, undoable".to_string()),
                    ),
            )
            .child(
                div()
                    .id("reflog-close")
                    .size(px(28.0))
                    .rounded_full()
                    .bg(theme::tint(theme.red, 0.08))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme::tint(theme.red, 0.18)))
                    .on_click(cx.listener(|view, _ev: &gpui::ClickEvent, _w, cx| view.close(cx)))
                    .child(icon("lucide/x", 14.0, theme.red)),
            );

        let card = div()
            .id("reflog-card")
            .w(px(640.0f32.min((window.bounds().size.width.as_f32() - 32.0).max(320.0))))
            .h(px(560.0f32.min((window.bounds().size.height.as_f32() - 32.0).max(320.0))))
            .flex()
            .flex_col()
            .overflow_hidden()
            .border_1()
            .border_color(theme.line_soft)
            .shadow(vec![gpui::BoxShadow::new(px(0.0), px(18.0), theme.shadow).blur_radius(px(50.0))])
            .bg(theme.surface_1)
            .font(theme.ui_font())
            .text_size(px(13.0 * scale))
            .text_color(theme.text)
            .track_focus(&self.focus_handle.clone())
            .on_key_down(cx.listener(|view, ev: &gpui::KeyDownEvent, _w, cx| {
                if ev.keystroke.key == "escape" {
                    cx.stop_propagation();
                    view.close(cx);
                }
            }))
            .child(header)
            .child(
                div()
                    .flex()
                    .items_center()
                    .px(px(16.0))
                    .pb(px(10.0))
                    .border_b_1()
                    .border_color(theme.line_soft)
                    .child(filters),
            )
            .children(dirty.then(|| {
                div()
                    .mx(px(16.0))
                    .mt(px(10.0))
                    .px(px(12.0))
                    .py(px(7.0))
                    .rounded_full()
                    .bg(theme::tint(theme.orange, 0.12))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(px(12.0 * scale))
                    .text_color(theme.orange)
                    .child(icon("lucide/alert-triangle", 13.0, theme.orange))
                    .child(
                        "Commit or stash your changes first - restoring moves the branch and rewrites the worktree"
                            .to_string(),
                    )
            }))
            .child(list);

        div()
            .id("reflog-overlay")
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
            .child(card)
            .into_any_element()
    }
}
