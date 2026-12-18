//! File history overlay (`FileHistoryModal.vue`, design 4B): commits that touched the file hang
//! on a lane rail with `+N −M` and a change bar scaled to the largest change; the diff pane below
//! toggles **This commit** (`commit_file_diff`) / **vs working tree** (`diff_to_worktree`).

use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::*;
use gpui::{
    AnyElement, ClickEvent, Context, Div, Entity, IntoElement, Render, SharedString, Stateful,
    UniformListScrollHandle, Window, div, px, uniform_list,
};

use cano_core::git::diff::DiffLine;
use cano_core::git::log::FileHistoryEntry;

use crate::graph::format::format_commit_date;
use crate::runtime;
use crate::state::feedback::Feedback;
use crate::state::ui::UiSettings;
use crate::theme::{self, Theme};
use crate::ui::icon::icon;

const ROW_H: f32 = 48.0;

#[derive(Debug, Clone, PartialEq)]
pub struct HistoryRequest {
    pub repo: String,
    pub file: String,
}

pub struct HistoryDeps {
    pub ui: Entity<UiSettings>,
    pub feedback: Entity<Feedback>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Scope {
    ThisCommit,
    VsWorktree,
}

pub struct FileHistoryModal {
    ui: Entity<UiSettings>,
    feedback: Entity<Feedback>,
    request: Option<HistoryRequest>,
    entries: Arc<[FileHistoryEntry]>,
    loading: bool,
    fullscreen: bool,
    load_seq: u64,
    selected: Option<String>,
    scope: Scope,
    diff_lines: Arc<[DiffLine]>,
    diff_loading: bool,
    diff_seq: u64,
    list_scroll: UniformListScrollHandle,
    diff_scroll: UniformListScrollHandle,
}

impl FileHistoryModal {
    pub fn new(_cx: &mut Context<Self>, deps: HistoryDeps) -> FileHistoryModal {
        FileHistoryModal {
            ui: deps.ui,
            feedback: deps.feedback,
            request: None,
            entries: Arc::from([]),
            loading: false,
            fullscreen: false,
            load_seq: 0,
            selected: None,
            scope: Scope::ThisCommit,
            diff_lines: Arc::from([]),
            diff_loading: false,
            diff_seq: 0,
            list_scroll: UniformListScrollHandle::default(),
            diff_scroll: UniformListScrollHandle::default(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.request.is_some()
    }

    pub fn toggle_fullscreen(&mut self, cx: &mut Context<Self>) {
        self.fullscreen = !self.fullscreen;
        cx.notify();
    }

    pub fn open(&mut self, cx: &mut Context<Self>, request: HistoryRequest) {
        self.request = Some(request.clone());
        self.entries = Arc::from([]);
        self.selected = None;
        self.scope = Scope::ThisCommit;
        self.diff_lines = Arc::from([]);
        self.list_scroll = UniformListScrollHandle::default();
        self.diff_scroll = UniformListScrollHandle::default();
        self.load(cx, request);
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.request = None;
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<Self>, request: HistoryRequest) {
        self.loading = true;
        self.load_seq += 1;
        let seq = self.load_seq;
        let repo = request.repo.clone();
        let file = request.file.clone();
        let rx = runtime::core_task(async move {
            cano_core::git::log::file_history(&repo, &file).await
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                if view.load_seq != seq {
                    return;
                }
                view.loading = false;
                match result {
                    Ok(Ok(entries)) => {
                        view.entries = Arc::from(entries);
                        if let Some(first) = view.entries.first() {
                            view.selected = Some(first.hash.clone());
                            view.load_diff(cx);
                        }
                    }
                    Ok(Err(e)) => {
                        view.feedback.update(cx, |feedback, _| feedback.notify_error(e));
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn load_diff(&mut self, cx: &mut Context<Self>) {
        let Some(req) = self.request.clone() else { return };
        let Some(hash) = self.selected.clone() else { return };
        self.diff_loading = true;
        self.diff_seq += 1;
        let seq = self.diff_seq;
        self.diff_scroll = UniformListScrollHandle::default();
        let repo = req.repo.clone();
        let file = req.file.clone();
        let scope = self.scope;
        let rx = runtime::core_task(async move {
            let lines = match scope {
                Scope::ThisCommit => {
                    cano_core::git::commits::commit_file_diff_with_meta(&repo, &hash, &file, None, false)
                        .await
                        .lines
                }
                Scope::VsWorktree => {
                    cano_core::git::commits::diff_to_worktree(&repo, &hash, &file).await?
                }
            };
            Ok::<_, String>(lines)
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(lines)) = rx.await {
                let _ = this.update(cx, |view, cx| {
                    if view.diff_seq != seq {
                        return;
                    }
                    view.diff_loading = false;
                    view.diff_lines = Arc::from(lines);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn select_entry(&mut self, cx: &mut Context<Self>, hash: String) {
        if self.selected.as_deref() == Some(hash.as_str()) {
            return;
        }
        self.selected = Some(hash);
        self.scope = Scope::ThisCommit;
        self.load_diff(cx);
        cx.notify();
    }

    fn set_scope(&mut self, cx: &mut Context<Self>, scope: Scope) {
        if self.scope == scope {
            return;
        }
        self.scope = scope;
        self.load_diff(cx);
        cx.notify();
    }
}

struct HistorySnap {
    entries: Arc<[FileHistoryEntry]>,
    theme: Theme,
    scale: f32,
    selected: Option<String>,
    max_change: u64,
    entity: Entity<FileHistoryModal>,
}

impl Render for FileHistoryModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::active(cx);
        let ui_snap = self.ui.read(cx).clone();
        let scale = (ui_snap.font_size as f32 / 14.0) * (ui_snap.zoom as f32 / 100.0);
        let Some(req) = self.request.clone() else {
            return div().into_any_element();
        };
        let right_offset = crate::views::panel_layout::right_panel_width(window, &ui_snap) + 12.0;
        let fullscreen = self.fullscreen;
        let overlay_w = window.bounds().size.width.as_f32() - if fullscreen { 0.0 } else { 12.0 + right_offset };
        let list_w = (overlay_w * 0.38).max(240.0);
        let (folder, name) = match req.file.rsplit_once('/') {
            Some((dir, file)) => (format!("{dir}/"), file.to_string()),
            None => (String::new(), req.file.clone()),
        };
        let scope_btn = |cx: &mut Context<Self>, label: &str, value: Scope, theme: &Theme| {
            let active = self.scope == value;
            let active_bg = theme::tint(theme.green, 0.14);
            div()
                .id(SharedString::from(format!("history-scope-{label}")))
                .h(px(24.0))
                .px(px(10.0))
                .rounded_full()
                .flex()
                .items_center()
                .cursor_pointer()
                .when(active, |b| b.bg(active_bg).font_weight(gpui::FontWeight::SEMIBOLD))
                .when(!active, |b| b.hover(move |style| style.text_color(theme.text)))
                .on_click(cx.listener(move |view, _ev, _w, cx| view.set_scope(cx, value)))
                .text_size(px(12.0 * scale))
                .text_color(if active { theme.green } else { theme.text_muted })
                .child(label.to_string())
        };
        let scope_pill = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(3.0))
            .p(px(2.0))
            .rounded_full()
            .border_1()
            .border_color(theme.line_soft)
            .bg(theme::tint(theme.surface_hover, 0.45))
            .child(scope_btn(cx, "This commit", Scope::ThisCommit, &theme))
            .child(scope_btn(cx, "vs working tree", Scope::VsWorktree, &theme));
        let actions = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(3.0))
            .p(px(2.0))
            .rounded_full()
            .border_1()
            .border_color(theme.line_soft)
            .bg(theme::tint(theme.surface_hover, 0.45))
            .child(header_btn(cx, "history-fullscreen", if fullscreen { "lucide/minimize" } else { "lucide/maximize" }, false, &theme, |view, _ev, _w, cx| view.toggle_fullscreen(cx)))
            .child(header_btn(cx, "history-close", "lucide/x", true, &theme, |view, _ev, _w, cx| view.close(cx)));

        let header = div()
            .h(px(38.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .flex_none()
            .bg(theme::mix(theme.surface_1, theme.surface_0, 0.72))
            .border_b_1()
            .border_color(theme.line_soft)
            .child(
                div()
                    .flex_none()
                    .text_size(px(13.0 * scale))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child("History of".to_string()),
            )
            .child(
                div()
                    .flex_none()
                    .max_w(px(320.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .px(px(7.0))
                    .py(px(2.0))
                    .rounded_full()
                    .bg(theme::tint(theme.teal, 0.12))
                    .font(theme.mono_font())
                    .text_size(px(11.0 * scale))
                    .text_color(theme.teal)
                    .child(if folder.is_empty() {
                        name.clone()
                    } else {
                        format!("{folder}{name}")
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .px(px(9.0))
                    .py(px(2.0))
                    .rounded_full()
                    .bg(theme.surface_3)
                    .text_size(px(11.0 * scale))
                    .text_color(theme.text_muted)
                    .child(format!("{} commits", self.entries.len())),
            )
            .child(div().flex_1())
            .child(scope_pill)
            .child(actions);

        let max_change = self
            .entries
            .iter()
            .map(|e| e.additions.unwrap_or(0) + e.deletions.unwrap_or(0))
            .max()
            .unwrap_or(0);

        let list_body: AnyElement = if self.loading {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.0 * scale))
                .text_color(theme.text_muted)
                .child("Loading history.".to_string())
                .into_any_element()
        } else if self.entries.is_empty() {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.0 * scale))
                .text_color(theme.text_muted)
                .child("No history for this file".to_string())
                .into_any_element()
        } else {
            let snap = Rc::new(HistorySnap {
                entries: self.entries.clone(),
                theme,
                scale,
                selected: self.selected.clone(),
                max_change,
                entity: cx.entity(),
            });
            let count = snap.entries.len();
            let scroll = self.list_scroll.clone();
            let list_snap = snap.clone();
            div()
                .flex_1()
                .min_h_0()
                .child(
                    uniform_list("history-rows", count, move |range, _window, _cx| {
                        range
                            .map(|idx| history_row(&list_snap, idx).into_any_element())
                            .collect::<Vec<_>>()
                    })
                    .track_scroll(&scroll)
                    .w_full()
                    .h_full(),
                )
                .into_any_element()
        };

        let head_hash: String = self.selected.as_deref().unwrap_or("").chars().take(7).collect();
        let scope_label = if self.scope == Scope::ThisCommit { "this commit" } else { "vs working tree" };
        let diff_head = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(8.0))
            .flex_none()
            .border_b_1()
            .border_color(theme.line_soft)
            .text_size(px(11.0 * scale))
            .text_color(theme.text_muted)
            .child(
                div()
                    .font(theme.mono_font())
                    .text_color(theme.text_secondary)
                    .child(head_hash),
            )
            .child(scope_label.to_string());

        let diff_body: AnyElement = if self.diff_loading {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.0 * scale))
                .text_color(theme.text_muted)
                .child("Loading diff.".to_string())
                .into_any_element()
        } else if self.diff_lines.is_empty() {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.0 * scale))
                .text_color(theme.text_muted)
                .child("No diff".to_string())
                .into_any_element()
        } else {
            let diff_snap = Rc::new(DiffSnapMini {
                lines: self.diff_lines.clone(),
                theme,
                scale,
            });
            let count = diff_snap.lines.len();
            let scroll = self.diff_scroll.clone();
            let list_snap = diff_snap.clone();
            div()
                .flex_1()
                .min_h_0()
                .py(px(6.0))
                .bg(theme.diff_bg)
                .child(
                    uniform_list("history-diff-rows", count, move |range, _window, _cx| {
                        range
                            .map(|idx| mini_diff_row(&list_snap, idx).into_any_element())
                            .collect::<Vec<_>>()
                    })
                    .track_scroll(&scroll)
                    .w_full()
                    .h_full(),
                )
                .into_any_element()
        };

        let body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .child(
                div()
                    .w(px(list_w))
                    .flex_none()
                    .h_full()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .border_r_1()
                    .border_color(theme.line_soft)
                    .pt(px(10.0))
                    .px(px(12.0))
                    .pb(px(16.0))
                    .child(list_body),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(diff_head)
                    .child(diff_body),
            );

        let card = div()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(if fullscreen { 0.0 } else { 12.0 }))
            .border_1()
            .border_color(theme.line_soft)
            .bg(theme.surface_1)
            .font(theme.ui_font())
            .text_size(px(13.0 * scale))
            .text_color(theme.text)
            .on_key_down(cx.listener(|view, ev: &gpui::KeyDownEvent, _w, cx| {
                if ev.keystroke.key == "escape" {
                    cx.stop_propagation();
                    view.close(cx);
                }
            }))
            .child(header)
            .child(body);
        let mut wrap = div().id("history-overlay").absolute().occlude().child(card);
        wrap = if fullscreen {
            wrap.left(px(0.0)).right(px(0.0)).top(px(0.0)).bottom(px(0.0))
        } else {
            wrap.left(px(6.0)).right(px(right_offset)).top(px(6.0)).bottom(px(6.0))
        };
        wrap.into_any_element()
    }
}

fn header_btn<F>(
    cx: &mut Context<FileHistoryModal>,
    id: &str,
    icon_name: &'static str,
    danger: bool,
    theme: &Theme,
    on_click: F,
) -> Stateful<Div>
where
    F: Fn(&mut FileHistoryModal, &ClickEvent, &mut Window, &mut Context<FileHistoryModal>) + 'static,
{
    div()
        .id(SharedString::from(id.to_string()))
        .size(px(24.0))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(danger, |b| b.bg(theme::tint(theme.red, 0.08)))
        .hover(move |style| {
            if danger {
                style.bg(theme::tint(theme.red, 0.18))
            } else {
                style.bg(theme.surface_hover)
            }
        })
        .on_click(cx.listener(on_click))
        .child(icon(icon_name, 15.0, if danger { theme.red } else { theme.text_muted }))
}

fn history_row(snap: &Rc<HistorySnap>, idx: usize) -> Stateful<Div> {
    let theme = &snap.theme;
    let scale = snap.scale;
    let entry = &snap.entries[idx];
    let selected = snap.selected.as_deref() == Some(entry.hash.as_str());
    let hash = entry.hash.clone();
    let entity = snap.entity.clone();
    let is_first = idx == 0;
    let is_last = idx + 1 >= snap.entries.len();
    let row_h = ROW_H * scale;
    let line_top = if is_first { 14.0 } else { 0.0 };
    let line_bottom = if is_last { row_h - 14.0 } else { 0.0 };
    let line_h = (row_h - line_top - line_bottom).max(0.0);
    let mut meta = div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .text_size(px(11.0 * scale))
        .text_color(theme.text_muted)
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .child(if entry.additions.is_some() {
                    format!("{} · {}", entry.author, format_commit_date(&entry.date))
                } else {
                    entry.author.clone()
                }),
        );
    if let (Some(a), Some(d)) = (entry.additions, entry.deletions) {
        let total = a + d;
        let frac = if snap.max_change > 0 { total as f32 / snap.max_change as f32 } else { 0.0 };
        let bar_w = 44.0 * frac;
        let add_w = if total > 0 { bar_w * a as f32 / total as f32 } else { 0.0 };
        let del_w = (bar_w - add_w).max(0.0);
        meta = meta
            .child(div().flex_none().text_color(theme.green).child(format!("+{a}")))
            .child(div().flex_none().text_color(theme.red).child(format!("-{d}")))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .w(px(44.0))
                    .h(px(5.0))
                    .overflow_hidden()
                    .rounded_full()
                    .bg(theme.surface_3)
                    .when(add_w > 0.0, |b| b.child(div().flex_none().h_full().w(px(add_w)).bg(theme.green)))
                    .when(del_w > 0.0, |b| b.child(div().flex_none().h_full().w(px(del_w)).bg(theme.red))),
            );
    } else {
        meta = meta.child(div().flex_none().child("binary".to_string()));
    }

    div()
        .id(SharedString::from(format!("history-entry-{idx}")))
        .w_full()
        .h(px(row_h))
        .flex()
        .gap(px(10.0))
        .cursor_pointer()
        .on_click(move |_ev, _w, cx: &mut gpui::App| {
            cx.stop_propagation();
            let h = hash.clone();
            let _ = entity.update(cx, |view, cx| view.select_entry(cx, h));
        })
        .child(
            div()
                .relative()
                .w(px(14.0))
                .flex_none()
                .h_full()
                .when(line_h > 0.0, |rail| {
                    rail.child(
                        div()
                            .absolute()
                            .left(px(6.0))
                            .top(px(line_top))
                            .w(px(2.0))
                            .h(px(line_h))
                            .bg(theme.teal),
                    )
                })
                .child(if selected {
                    div()
                        .absolute()
                        .left(px(-1.0))
                        .top(px(6.0))
                        .size(px(16.0))
                        .rounded_full()
                        .bg(theme::tint(theme.teal, 0.25))
                        .child(
                            div()
                                .absolute()
                                .left(px(2.0))
                                .top(px(2.0))
                                .size(px(12.0))
                                .rounded_full()
                                .bg(theme.surface_1)
                                .border_2()
                                .border_color(theme.teal),
                        )
                        .into_any_element()
                } else {
                    div()
                        .absolute()
                        .left(px(0.0))
                        .top(px(7.0))
                        .size(px(14.0))
                        .rounded_full()
                        .bg(theme::tint(theme.surface_1, 1.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(div().size(px(10.0)).rounded_full().bg(theme.teal))
                        .into_any_element()
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .my(px(2.0))
                .px(px(10.0))
                .pt(px(5.0))
                .pb(px(6.0))
                .rounded(px(12.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .bg(if selected { theme.surface_selected } else { theme::with_alpha(theme.canvas, 0.0) })
                .when(!selected, |c| c.hover(move |style| style.bg(theme.surface_hover)))
                .child(
                    div()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(12.0 * scale))
                        .when(selected, |s| s.font_weight(gpui::FontWeight::SEMIBOLD))
                        .text_color(theme.text)
                        .child(entry.subject.clone()),
                )
                .child(meta),
        )
}

struct DiffSnapMini {
    lines: Arc<[DiffLine]>,
    theme: Theme,
    scale: f32,
}

fn mini_diff_row(snap: &Rc<DiffSnapMini>, idx: usize) -> Stateful<Div> {
    let theme = &snap.theme;
    let scale = snap.scale;
    let line = &snap.lines[idx];
    let bg = match line.kind {
        "add" => theme::tint(theme.diff_add, theme.diff_row_tint),
        "del" => theme::tint(theme.diff_del, theme.diff_row_tint),
        "hunk" | "meta" => theme.surface_2,
        _ => theme::with_alpha(theme.canvas, 0.0),
    };
    let number = if line.kind == "del" { line.old_no } else { line.new_no };
    let text_color = match line.kind {
        "ctx" => theme.text_secondary,
        "hunk" | "meta" => theme.text_muted,
        _ => theme.text,
    };
    let body = crate::views::diff::body_of(&line.text);
    let shown = if line.kind == "hunk" || line.kind == "meta" {
        line.text.clone()
    } else {
        body.replace('\t', "    ")
    };
    div()
        .id(SharedString::from(format!("history-diff-{idx}")))
        .w_full()
        .h(px(20.0 * scale))
        .flex()
        .items_center()
        .bg(bg)
        .font(theme.mono_font())
        .text_size(px(12.0 * scale))
        .child(
            div()
                .w(px(46.0 * scale))
                .flex_none()
                .text_right()
                .pr(px(8.0))
                .text_size(px(11.0 * scale))
                .text_color(theme.text_muted)
                .child(number.map(|n| n.to_string()).unwrap_or_default()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_color(text_color)
                .child(shown),
        )
}
