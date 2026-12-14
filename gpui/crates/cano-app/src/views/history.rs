//! File history overlay (`FileHistoryModal.vue`, design 4B): commits that touched the file hang
//! on a lane rail with `+N −M` and a change bar scaled to the largest change; the diff pane below
//! toggles **This commit** (`commit_file_diff`) / **vs working tree** (`diff_to_worktree`).

use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::*;
use gpui::{
    AnyElement, ClickEvent, Context, Div, Entity, Hsla, IntoElement, Render, SharedString, Stateful,
    UniformListScrollHandle, Window, div, px, uniform_list,
};

use cano_core::git::diff::DiffLine;
use cano_core::git::log::FileHistoryEntry;

use crate::graph::format::format_commit_date;
use crate::graph::palettes;
use crate::runtime;
use crate::state::feedback::Feedback;
use crate::state::repo::RepoStore;
use crate::state::ui::UiSettings;
use crate::theme::{self, Theme};
use crate::ui::icon::icon;

const ROW_H: f32 = 34.0;

#[derive(Debug, Clone, PartialEq)]
pub struct HistoryRequest {
    pub repo: String,
    pub file: String,
}

pub struct HistoryDeps {
    pub repos: Entity<RepoStore>,
    pub ui: Entity<UiSettings>,
    pub feedback: Entity<Feedback>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Scope {
    ThisCommit,
    VsWorktree,
}

pub struct FileHistoryModal {
    repos: Entity<RepoStore>,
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
            repos: deps.repos,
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
    palette: Rc<Vec<Hsla>>,
    selected: Option<String>,
    max_change: u64,
    entity: Entity<FileHistoryModal>,
}

impl Render for FileHistoryModal {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::active(cx);
        let ui_snap = self.ui.read(cx).clone();
        let scale = (ui_snap.font_size as f32 / 14.0) * (ui_snap.zoom as f32 / 100.0);
        let Some(req) = self.request.clone() else {
            return div().into_any_element();
        };
        let right_offset = ui_snap.right_panel_width + 12.0;
        let fullscreen = self.fullscreen;
        let (folder, name) = match req.file.rsplit_once('/') {
            Some((dir, file)) => (format!("{dir}/"), file.to_string()),
            None => (String::new(), req.file.clone()),
        };

        let header = div()
            .h(px(42.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap_2()
            .flex_none()
            .border_b_1()
            .border_color(theme.line_soft)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_size(px(13.0 * scale))
                    .child(div().text_color(theme.text_muted).child(folder))
                    .child(div().font_weight(gpui::FontWeight::SEMIBOLD).text_color(theme.text).child(name)),
            )
            .child(
                div()
                    .text_size(px(11.0 * scale))
                    .text_color(theme.text_muted)
                    .child("File history".to_string()),
            )
            .child(div().flex_1())
            .child(header_btn(cx, "history-fullscreen", if fullscreen { "lucide/minimize" } else { "lucide/maximize" }, &theme, |view, _ev, _w, cx| view.toggle_fullscreen(cx)))
            .child(header_btn(cx, "history-close", "lucide/x", &theme, |view, _ev, _w, cx| view.close(cx)));

        let palette: Vec<Hsla> = palettes::lane_palette_colors(&ui_snap.lane_palette)
            .iter()
            .map(|p| theme::hsla(*p))
            .collect();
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
                .child("Loading history…".to_string())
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
                palette: Rc::new(palette),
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

        // Scope toggle + diff pane
        let scope_btn = |cx: &mut Context<Self>, label: &str, value: Scope, theme: &Theme| {
            let active = self.scope == value;
            div()
                .id(SharedString::from(format!("history-scope-{label}")))
                .h(px(24.0))
                .px(px(10.0))
                .rounded_full()
                .flex()
                .items_center()
                .cursor_pointer()
                .bg(if active { theme.surface_selected } else { theme::with_alpha(theme.surface_2, 0.0) })
                .hover(move |style| style.bg(theme.surface_hover))
                .on_click(cx.listener(move |view, _ev, _w, cx| view.set_scope(cx, value)))
                .text_size(px(12.0 * scale))
                .font_weight(if active { gpui::FontWeight::SEMIBOLD } else { gpui::FontWeight::NORMAL })
                .text_color(if active { theme.text } else { theme.text_secondary })
                .child(label.to_string())
        };
        let scope_bar = div()
            .h(px(34.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap_1()
            .flex_none()
            .border_t_1()
            .border_color(theme.line_soft)
            .child(div().flex().items_center().gap(px(2.0)).p(px(2.0)).rounded_full().border_1().border_color(theme.line).bg(theme.surface_2)
                .child(scope_btn(cx, "This commit", Scope::ThisCommit, &theme))
                .child(scope_btn(cx, "vs working tree", Scope::VsWorktree, &theme)));

        let diff_body: AnyElement = if self.diff_loading {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.0 * scale))
                .text_color(theme.text_muted)
                .child("Loading diff…".to_string())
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

        let card = div()
            .size_full()
            .flex()
            .flex_col()
            .rounded(px(12.0))
            .border_1()
            .border_color(theme.line)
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
            .child(div().h(px(210.0)).flex_none().flex().flex_col().child(list_body))
            .child(scope_bar)
            .child(diff_body);
        let mut wrap = div().id("history-overlay").absolute().child(card);
        wrap = if fullscreen {
            wrap.left(px(8.0)).right(px(8.0)).top(px(8.0)).bottom(px(8.0))
        } else {
            wrap.left(px(8.0)).right(px(right_offset)).top(px(56.0)).bottom(px(8.0))
        };
        wrap.into_any_element()
    }
}

fn header_btn<F>(
    cx: &mut Context<FileHistoryModal>,
    id: &str,
    icon_name: &'static str,
    theme: &Theme,
    on_click: F,
) -> Stateful<Div>
where
    F: Fn(&mut FileHistoryModal, &ClickEvent, &mut Window, &mut Context<FileHistoryModal>) + 'static,
{
    div()
        .id(SharedString::from(id.to_string()))
        .size(px(26.0))
        .rounded_full()
        .border_1()
        .border_color(theme.line)
        .bg(theme.surface_2)
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |style| style.bg(theme.surface_hover))
        .on_click(cx.listener(on_click))
        .child(icon(icon_name, 13.0, theme.text_secondary))
}

fn history_row(snap: &Rc<HistorySnap>, idx: usize) -> Stateful<Div> {
    let theme = &snap.theme;
    let scale = snap.scale;
    let entry = &snap.entries[idx];
    let lane_color = snap.palette[entry.lane % snap.palette.len().max(1)];
    let selected = snap.selected.as_deref() == Some(entry.hash.as_str());
    let hash = entry.hash.clone();
    let entity = snap.entity.clone();
    let (add_text, del_text, bar_frac) = match (entry.additions, entry.deletions) {
        (Some(a), Some(d)) => {
            let frac = if snap.max_change > 0 {
                (a + d) as f32 / snap.max_change as f32
            } else {
                0.0
            };
            (format!("+{a}"), format!("/{d}").replace('/', "−"), frac)
        }
        _ => ("binary".to_string(), String::new(), 0.0),
    };
    let is_last = idx + 1 >= snap.entries.len();
    div()
        .id(SharedString::from(format!("history-entry-{idx}")))
        .w_full()
        .h(px(ROW_H * scale))
        .mx(px(6.0))
        .pl(px(8.0))
        .pr(px(10.0))
        .rounded(px(6.0))
        .flex()
        .items_center()
        .gap_2()
        .cursor_pointer()
        .bg(if selected { theme.surface_selected } else { theme::with_alpha(theme.canvas, 0.0) })
        .hover(move |style| style.bg(theme.surface_hover))
        .on_click(move |_ev, _w, cx: &mut gpui::App| {
            cx.stop_propagation();
            let h = hash.clone();
            let _ = entity.update(cx, |view, cx| view.select_entry(cx, h));
        })
        .child(
            div()
                .w(px(16.0))
                .flex_none()
                .h_full()
                .relative()
                .child(
                    div()
                        .absolute()
                        .left(px(7.0))
                        .top(px(ROW_H * scale / 2.0 - 3.0))
                        .size(px(7.0))
                        .rounded_full()
                        .bg(lane_color),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(10.0))
                        .top(px(ROW_H * scale / 2.0 + 4.0))
                        .w(px(1.0))
                        .h(if is_last { px(0.0) } else { px(ROW_H * scale / 2.0) })
                        .bg(lane_color),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(px(12.0 * scale))
                .text_color(theme.text)
                .child(entry.subject.clone()),
        )
        .child(
            div()
                .flex_none()
                .text_size(px(11.0 * scale))
                .text_color(theme.text_muted)
                .child(format!("{} · {}", entry.author, format_commit_date(&entry.date))),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .gap_1()
                .font(theme.mono_font())
                .text_size(px(11.0 * scale))
                .child(div().text_color(theme.green).child(add_text))
                .child(div().text_color(theme.red).child(del_text)),
        )
        .child(
            div()
                .w(px(44.0))
                .flex_none()
                .h(px(5.0))
                .rounded_full()
                .bg(theme.surface_2)
                .child(
                    div()
                        .h_full()
                        .w(px((44.0 * bar_frac).max(if bar_frac > 0.0 { 3.0 } else { 0.0 })))
                        .rounded_full()
                        .bg(if entry.deletions.unwrap_or(0) > 0 && entry.additions.unwrap_or(0) == 0 {
                            theme.red
                        } else {
                            theme.green
                        }),
                ),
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
