//! Blame overlay (`BlameModal.vue`): per-line authorship grouped into commit blocks (initials +
//! name + age at block starts only), a 4-level age heat stripe, hash copy, and "Show in graph"
//! (selects + scrolls when the commit is on a loaded graph page, warns otherwise).

use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::*;
use gpui::{
    AnyElement, ClickEvent, Context, Div, Entity, Hsla, IntoElement, Render, SharedString, Stateful,
    UniformListScrollHandle, Window, div, px, uniform_list,
};

use cano_core::git::log::BlameLine;

use crate::graph::palettes;
use crate::runtime;
use crate::state::feedback::{Feedback, ToastKind};
use crate::state::repo::RepoStore;
use crate::state::ui::UiSettings;
use crate::theme::{self, Theme};
use crate::ui::icon::icon;
use crate::views::graph::GraphView;

const ROW_H: f32 = 20.0;

#[derive(Debug, Clone, PartialEq)]
pub struct BlameRequest {
    pub repo: String,
    pub file: String,
    pub rev: Option<String>,
}

pub struct BlameDeps {
    pub repos: Entity<RepoStore>,
    pub ui: Entity<UiSettings>,
    pub feedback: Entity<Feedback>,
    pub graph: Entity<GraphView>,
}

pub struct BlameModal {
    repos: Entity<RepoStore>,
    ui: Entity<UiSettings>,
    feedback: Entity<Feedback>,
    graph: Entity<GraphView>,
    request: Option<BlameRequest>,
    lines: Arc<[BlameLine]>,
    loading: bool,
    fullscreen: bool,
    load_seq: u64,
    scroll: UniformListScrollHandle,
}

impl BlameModal {
    pub fn new(_cx: &mut Context<Self>, deps: BlameDeps) -> BlameModal {
        BlameModal {
            repos: deps.repos,
            ui: deps.ui,
            feedback: deps.feedback,
            graph: deps.graph,
            request: None,
            lines: Arc::from([]),
            loading: false,
            fullscreen: false,
            load_seq: 0,
            scroll: UniformListScrollHandle::default(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.request.is_some()
    }

    pub fn toggle_fullscreen(&mut self, cx: &mut Context<Self>) {
        self.fullscreen = !self.fullscreen;
        cx.notify();
    }

    pub fn open(&mut self, cx: &mut Context<Self>, request: BlameRequest) {
        self.request = Some(request.clone());
        self.lines = Arc::from([]);
        self.scroll = UniformListScrollHandle::default();
        self.load(cx, request);
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.request = None;
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<Self>, request: BlameRequest) {
        self.loading = true;
        self.load_seq += 1;
        let seq = self.load_seq;
        let repo = request.repo.clone();
        let file = request.file.clone();
        let rev = request.rev.clone();
        let rx = runtime::core_task(async move {
            cano_core::git::log::blame(&repo, &file, rev.as_deref()).await
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                if view.load_seq != seq {
                    return;
                }
                view.loading = false;
                match result {
                    Ok(Ok(lines)) => view.lines = Arc::from(lines),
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

    fn show_in_graph(&self, cx: &mut Context<Self>, hash: String) {
        let graph = self.graph.clone();
        let feedback = self.feedback.clone();
        let hash_clone = hash.clone();
        graph.update(cx, |graph, cx| {
            if !graph.reveal_commit(&hash_clone, cx) {
                feedback.update(cx, |feedback, _| {
                    feedback.notify(
                        "That commit is not on the graph's loaded pages yet",
                        Some(ToastKind::Warning),
                    );
                });
            }
        });
        let _ = hash;
    }
}

/// `formatAge` (utils/format.ts): today / Nd / Nw / Nmo / Ny against now.
pub fn format_age(date_iso: &str) -> String {
    let Ok(date) = chrono::DateTime::parse_from_rfc3339(date_iso) else {
        return String::new();
    };
    let now = chrono::offset::Local::now();
    let days = (now.timestamp() - date.timestamp()).div_euclid(86_400);
    if days < 1 {
        "today".to_string()
    } else if days < 7 {
        format!("{days}d")
    } else if days < 35 {
        format!("{}w", days / 7)
    } else if days < 365 {
        format!("{}mo", (days / 30).max(1))
    } else {
        format!("{}y", days / 365)
    }
}

/// Heat level 0 (newest) .. 3 (oldest) by age-rank quantile over distinct block dates,
/// mirroring BlameModal's 4-level stripe. Returns one level per line.
fn heat_levels(lines: &[BlameLine]) -> Vec<usize> {
    let mut stamps: Vec<i64> = lines
        .iter()
        .map(|l| chrono::DateTime::parse_from_rfc3339(&l.date).map(|d| d.timestamp()).unwrap_or(0))
        .collect();
    stamps.sort_unstable();
    stamps.dedup();
    let total = stamps.len().max(1) as f64;
    lines
        .iter()
        .map(|l| {
            let ts = chrono::DateTime::parse_from_rfc3339(&l.date).map(|d| d.timestamp()).unwrap_or(0);
            let rank = stamps.partition_point(|&s| s < ts) as f64; // 0 = oldest
            let from_newest = (total - 1.0 - rank) / total; // 0 = newest block
            ((from_newest * 4.0) as usize).min(3)
        })
        .collect()
}

fn avatar_inits(name: &str) -> String {
    let mut out = String::new();
    for part in name.split_whitespace().take(2) {
        if let Some(ch) = part.chars().next() {
            out.push_str(&ch.to_uppercase().to_string());
        }
    }
    if out.is_empty() { "?".to_string() } else { out }
}

fn avatar_color(hash: &str) -> Hsla {
    let mut h: u64 = 0xcbf2_9ce4;
    for b in hash.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    let packed = palettes::lane_palette_colors("vivid")[(h % 10) as usize];
    theme::hsla(packed)
}

struct BlameSnap {
    lines: Arc<[BlameLine]>,
    theme: Theme,
    scale: f32,
    heat: Rc<Vec<usize>>,
    entity: Entity<BlameModal>,
}

impl Render for BlameModal {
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
                    .child("Blame".to_string()),
            )
            .child(div().flex_1())
            .child(header_btn(cx, "blame-fullscreen", if fullscreen { "lucide/minimize" } else { "lucide/maximize" }, &theme, |view, _ev, _w, cx| view.toggle_fullscreen(cx)))
            .child(header_btn(cx, "blame-close", "lucide/x", &theme, |view, _ev, _w, cx| view.close(cx)));

        let body: AnyElement = if self.loading {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.0 * scale))
                .text_color(theme.text_muted)
                .child("Loading blame…".to_string())
                .into_any_element()
        } else if self.lines.is_empty() {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.0 * scale))
                .text_color(theme.text_muted)
                .child("Nothing to blame".to_string())
                .into_any_element()
        } else {
            let snap = Rc::new(BlameSnap {
                lines: self.lines.clone(),
                theme,
                scale,
                heat: Rc::new(heat_levels(&self.lines)),
                entity: cx.entity(),
            });
            let count = snap.lines.len();
            let scroll = self.scroll.clone();
            let list_snap = snap.clone();
            div()
                .flex_1()
                .min_h_0()
                .child(
                    uniform_list("blame-rows", count, move |range, _window, _cx| {
                        range
                            .map(|idx| blame_row(&list_snap, idx).into_any_element())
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
            .child(body);
        let mut wrap = div().id("blame-overlay").absolute().child(card);
        wrap = if fullscreen {
            wrap.left(px(8.0)).right(px(8.0)).top(px(8.0)).bottom(px(8.0))
        } else {
            wrap.left(px(8.0)).right(px(right_offset)).top(px(56.0)).bottom(px(8.0))
        };
        wrap.into_any_element()
    }
}

fn header_btn<F>(
    cx: &mut Context<BlameModal>,
    id: &str,
    icon_name: &'static str,
    theme: &Theme,
    on_click: F,
) -> Stateful<Div>
where
    F: Fn(&mut BlameModal, &ClickEvent, &mut Window, &mut Context<BlameModal>) + 'static,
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

fn heat_color(theme: &Theme, level: usize) -> Hsla {
    // Newest blocks carry the strongest teal; older fade toward the line colour.
    let alpha = [0.85f32, 0.55, 0.32, 0.16][level.min(3)];
    theme::with_alpha(theme.teal, alpha)
}

fn blame_row(snap: &Rc<BlameSnap>, idx: usize) -> Stateful<Div> {
    let theme = &snap.theme;
    let scale = snap.scale;
    let line = &snap.lines[idx];
    let block_start = idx == 0 || snap.lines[idx - 1].hash != line.hash;
    let mut row = div()
        .id(SharedString::from(format!("blame-row-{idx}")))
        .w_full()
        .h(px(ROW_H * scale))
        .flex()
        .items_center()
        .font(theme.mono_font())
        .text_size(px(12.0 * scale))
        .child(
            div()
                .w(px(4.0))
                .flex_none()
                .h_full()
                .bg(heat_color(theme, snap.heat[idx])),
        )
        .child(
            div()
                .w(px(44.0 * scale))
                .flex_none()
                .text_right()
                .pr(px(8.0))
                .text_size(px(11.0 * scale))
                .text_color(theme.text_muted)
                .child(line.line_number.to_string()),
        );
    if block_start {
        let entity = snap.entity.clone();
        let hash = line.hash.clone();
        let show_hash = hash.clone();
        let feedback = entity.clone();
        row = row.child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .flex_none()
                .child(
                    div()
                        .size(px(16.0))
                        .rounded_full()
                        .bg(avatar_color(&line.hash))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(8.0 * scale))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme.canvas)
                        .child(avatar_inits(&line.author)),
                )
                .child(
                    div()
                        .max_w(px(150.0 * scale))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(11.0 * scale))
                        .font(theme.ui_font())
                        .text_color(theme.text)
                        .child(line.author.clone()),
                )
                .child(
                    div()
                        .text_size(px(11.0 * scale))
                        .font(theme.ui_font())
                        .text_color(theme.text_muted)
                        .child(format_age(&line.date)),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("blame-hash-{idx}")))
                        .px(px(6.0))
                        .py(px(1.0))
                        .rounded_full()
                        .bg(theme::tint(theme.yellow, 0.18))
                        .text_size(px(10.0 * scale))
                        .font(theme.mono_font())
                        .text_color(theme.yellow)
                        .cursor_pointer()
                        .on_click(move |_ev, _w, cx: &mut gpui::App| {
                            cx.stop_propagation();
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(show_hash.clone()));
                            let _ = feedback.update(cx, |view, cx| {
                                view.feedback.update(cx, |feedback, _| {
                                    feedback.notify("Hash copied", Some(ToastKind::Success));
                                });
                            });
                        })
                        .child(line.hash.chars().take(7).collect::<String>()),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("blame-graph-{idx}")))
                        .h(px(16.0))
                        .px(px(6.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .bg(theme.surface_2)
                        .text_size(px(10.0 * scale))
                        .font(theme.ui_font())
                        .text_color(theme.teal)
                        .on_click(move |_ev, _w, cx: &mut gpui::App| {
                            cx.stop_propagation();
                            let h = hash.clone();
                            let _ = entity.update(cx, |view, cx| view.show_in_graph(cx, h));
                        })
                        .child("Show in graph".to_string()),
                ),
            );
    } else {
        row = row.child(div().w(px(150.0 * scale + 110.0)).flex_none());
    }
    row.child(
        div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_color(theme.text_secondary)
            .child(display_line(&line.content)),
    )
}

fn display_line(content: &str) -> String {
    if content.contains('\t') {
        content.replace('\t', "    ")
    } else {
        content.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn age_buckets_match_vue() {
        let now = chrono::Local::now();
        let ago = |days: i64| (now - chrono::Duration::days(days)).to_rfc3339();
        assert_eq!(format_age(&ago(0)), "today");
        assert_eq!(format_age(&ago(3)), "3d");
        assert_eq!(format_age(&ago(14)), "2w");
        assert_eq!(format_age(&ago(90)), "3mo");
        assert_eq!(format_age(&ago(730)), "2y");
        assert_eq!(format_age("not-a-date"), "");
    }

    #[test]
    fn initials_take_first_two_words() {
        assert_eq!(avatar_inits("Ada Lovelace"), "AL");
        assert_eq!(avatar_inits("cher"), "C");
        assert_eq!(avatar_inits(""), "?");
    }
}
