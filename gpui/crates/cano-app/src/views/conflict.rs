//! ConflictView overlay (ours | output | theirs + 220px navigator): block-level picking over
//! the conflict markers in the working-tree file. Simplified vs the Vue original — choices are
//! per-block (ours/theirs/both) instead of per-line, and the output pane is read-only
//! (no manual edit). Save writes the composed file via `save_resolved_file` (which also stages
//! it); Mark resolved stages the file as-is. Binary conflicts offer Keep ours/theirs.

use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::*;
use gpui::{
    AnyElement, ClickEvent, Context, Div, Entity, IntoElement, KeyDownEvent, Render,
    ScrollStrategy, SharedString, Stateful, UniformListScrollHandle, Window, div, px, uniform_list,
};

use crate::runtime;
use crate::state::feedback::{Feedback, ToastKind};
use crate::state::repo::RepoStore;
use crate::state::ui::UiSettings;
use crate::theme::{self, Theme};
use crate::ui::icon::icon;

const ROW_H: f32 = 20.0;

#[derive(Debug, Clone, PartialEq)]
pub struct ConflictRequest {
    pub repo: String,
    pub file: String,
}

pub struct ConflictDeps {
    pub repos: Entity<RepoStore>,
    pub ui: Entity<UiSettings>,
    pub feedback: Entity<Feedback>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Choice {
    Open,
    Ours,
    Theirs,
    Both,
}

impl Choice {
    fn next(self) -> Choice {
        match self {
            Choice::Open => Choice::Ours,
            Choice::Ours => Choice::Theirs,
            Choice::Theirs => Choice::Both,
            Choice::Both => Choice::Open,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Choice::Open => "open",
            Choice::Ours => "ours",
            Choice::Theirs => "theirs",
            Choice::Both => "both",
        }
    }
}

#[derive(Debug, Clone)]
enum Segment {
    Common(Vec<String>),
    Conflict { ours: Vec<String>, theirs: Vec<String> },
}

#[derive(Debug, Clone)]
enum PaneRow {
    Common(String),
    Banner { block: usize },
    Line(String),
    Empty,
}

pub struct ConflictView {
    repos: Entity<RepoStore>,
    ui: Entity<UiSettings>,
    feedback: Entity<Feedback>,
    request: Option<ConflictRequest>,
    segments: Arc<[Segment]>,
    choices: Vec<Choice>,
    binary: bool,
    loading: bool,
    has_markers: bool,
    ends_with_newline: bool,
    ours_label: String,
    theirs_label: String,
    current_block: usize,
    fullscreen: bool,
    scroll: UniformListScrollHandle,
    load_seq: u64,
}

impl ConflictView {
    pub fn new(_cx: &mut Context<Self>, deps: ConflictDeps) -> ConflictView {
        ConflictView {
            repos: deps.repos,
            ui: deps.ui,
            feedback: deps.feedback,
            request: None,
            segments: Arc::from([]),
            choices: Vec::new(),
            binary: false,
            loading: false,
            has_markers: false,
            ends_with_newline: true,
            ours_label: "ours".into(),
            theirs_label: "theirs".into(),
            current_block: 0,
            fullscreen: false,
            scroll: UniformListScrollHandle::default(),
            load_seq: 0,
        }
    }

    pub fn is_open(&self) -> bool {
        self.request.is_some()
    }

    pub fn toggle_fullscreen(&mut self, cx: &mut Context<Self>) {
        self.fullscreen = !self.fullscreen;
        cx.notify();
    }

    pub fn open(&mut self, cx: &mut Context<Self>, request: ConflictRequest) {
        self.request = Some(request.clone());
        self.segments = Arc::from([]);
        self.choices.clear();
        self.binary = false;
        self.has_markers = false;
        self.current_block = 0;
        self.scroll = UniformListScrollHandle::default();
        self.load(cx, request);
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.request = None;
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<Self>, request: ConflictRequest) {
        self.loading = true;
        self.load_seq += 1;
        let seq = self.load_seq;
        let repo = request.repo.clone();
        let file = request.file.clone();
        let rx = runtime::core_task(async move {
            let versions = cano_core::git::merge::conflict_versions(&repo, &file).await;
            let text = cano_core::git::merge::read_conflict_file(&repo, &file);
            let state = cano_core::git::refs::repo_state(&repo);
            Ok::<_, String>((versions, text, state))
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                if view.load_seq != seq {
                    return;
                }
                view.loading = false;
                if let Ok(Ok((versions, text, state))) = result {
                    view.binary = versions.binary;
                    view.ours_label = state
                        .merge_source
                        .clone()
                        .map(|_| "HEAD".to_string())
                        .unwrap_or_else(|| "ours".to_string());
                    let _ = &state;
                    view.theirs_label = state.merge_source.clone().unwrap_or_else(|| "theirs".into());
                    if state.cherry_pick_source.is_some() {
                        view.theirs_label = state.cherry_pick_source.clone().unwrap_or_default();
                    }
                    match text {
                        Some(content) => {
                            view.ends_with_newline = content.ends_with('\n');
                            let (segments, has_markers) = parse_conflict(&content);
                            let blocks = segments
                                .iter()
                                .filter(|s| matches!(s, Segment::Conflict { .. }))
                                .count();
                            view.has_markers = has_markers;
                            view.choices = vec![Choice::Open; blocks];
                            view.segments = Arc::from(segments);
                        }
                        None => {
                            view.segments = Arc::from([]);
                            view.has_markers = false;
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn block_count(&self) -> usize {
        self.choices.len()
    }

    fn resolved_count(&self) -> usize {
        self.choices.iter().filter(|c| **c != Choice::Open).count()
    }

    fn set_choice(&mut self, cx: &mut Context<Self>, block: usize, choice: Choice) {
        if let Some(slot) = self.choices.get_mut(block) {
            *slot = choice;
            self.current_block = block;
            cx.notify();
        }
    }

    fn cycle_choice(&mut self, cx: &mut Context<Self>, block: usize) {
        if let Some(slot) = self.choices.get_mut(block) {
            *slot = slot.next();
            self.current_block = block;
            cx.notify();
        }
    }

    fn take_all(&mut self, cx: &mut Context<Self>, choice: Choice) {
        for slot in &mut self.choices {
            *slot = choice;
        }
        cx.notify();
    }

    fn composed_content(&self) -> String {
        let mut out: Vec<String> = Vec::new();
        let mut block = 0usize;
        for segment in self.segments.iter() {
            match segment {
                Segment::Common(lines) => out.extend(lines.iter().cloned()),
                Segment::Conflict { ours, theirs } => {
                    match self.choices.get(block).copied().unwrap_or(Choice::Open) {
                        Choice::Ours => out.extend(ours.iter().cloned()),
                        Choice::Theirs => out.extend(theirs.iter().cloned()),
                        Choice::Both => {
                            out.extend(ours.iter().cloned());
                            out.extend(theirs.iter().cloned());
                        }
                        Choice::Open => {}
                    }
                    block += 1;
                }
            }
        }
        let mut text = out.join("\n");
        if self.ends_with_newline && !text.is_empty() {
            text.push('\n');
        }
        text
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(req) = self.request.clone() else { return };
        if self.resolved_count() < self.block_count() {
            return;
        }
        let content = self.composed_content();
        let repo = req.repo.clone();
        let file = req.file.clone();
        let file_msg = file.clone();
        let feedback = self.feedback.clone();
        let repos = self.repos.clone();
        let rx = runtime::core_task(async move {
            cano_core::git::merge::save_resolved_file(&repo, &file, &content)
                .await
                .map_err(|e| e)?;
            cano_core::git::status::status_for(&repo).await
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                match result {
                    Ok(Ok(status)) => {
                        repos.update(cx, |repos, _| repos.apply_status(status));
                        feedback.update(cx, |feedback, cx| {
                            feedback.notify(
                                format!("{}: conflicts resolved", file_msg),
                                Some(ToastKind::Success),
                            );
                            cx.notify();
                        });
                        view.close(cx);
                    }
                    Ok(Err(e)) => {
                        feedback.update(cx, |feedback, _| feedback.notify_error(e));
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn mark_resolved(&mut self, cx: &mut Context<Self>) {
        let Some(req) = self.request.clone() else { return };
        let repo = req.repo.clone();
        let file = req.file.clone();
        let file_msg = file.clone();
        let feedback = self.feedback.clone();
        let repos = self.repos.clone();
        let rx = runtime::core_task(async move {
            cano_core::git::merge::mark_resolved(&repo, &[file.clone()]).await?;
            cano_core::git::status::status_for(&repo).await
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                match result {
                    Ok(Ok(status)) => {
                        repos.update(cx, |repos, _| repos.apply_status(status));
                        feedback.update(cx, |feedback, cx| {
                            feedback.notify(
                                format!("{}: marked resolved", file_msg),
                                Some(ToastKind::Success),
                            );
                            cx.notify();
                        });
                        view.close(cx);
                    }
                    Ok(Err(e)) => {
                        feedback.update(cx, |feedback, _| feedback.notify_error(e));
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn keep_side(&mut self, cx: &mut Context<Self>, side: &'static str) {
        let Some(req) = self.request.clone() else { return };
        let repo = req.repo.clone();
        let file = req.file.clone();
        let file_msg = file.clone();
        let feedback = self.feedback.clone();
        let repos = self.repos.clone();
        let side_owned = side.to_string();
        let rx = runtime::core_task(async move {
            cano_core::git::merge::checkout_side(&repo, &file, &side_owned).await?;
            cano_core::git::merge::mark_resolved(&repo, &[file.clone()]).await?;
            cano_core::git::status::status_for(&repo).await
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                match result {
                    Ok(Ok(status)) => {
                        repos.update(cx, |repos, _| repos.apply_status(status));
                        feedback.update(cx, |feedback, cx| {
                            feedback.notify(
                                format!("{}: kept {}", file_msg, if side == "ours" { "ours" } else { "theirs" }),
                                Some(ToastKind::Success),
                            );
                            cx.notify();
                        });
                        view.close(cx);
                    }
                    Ok(Err(e)) => {
                        feedback.update(cx, |feedback, _| feedback.notify_error(e));
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn go_to_block(&mut self, cx: &mut Context<Self>, block: usize) {
        if self.block_count() == 0 {
            return;
        }
        self.current_block = block % self.block_count();
        // Banner rows are the first row of each block in the aligned row model; find its
        // index by walking segments.
        let mut row = 0usize;
        let mut current = 0usize;
        for segment in self.segments.iter() {
            match segment {
                Segment::Common(lines) => row += lines.len(),
                Segment::Conflict { ours, theirs } => {
                    if current == self.current_block {
                        break;
                    }
                    row += aligned_block_height(ours, theirs, self.choices.get(current).copied().unwrap_or(Choice::Open));
                    current += 1;
                }
            }
        }
        self.scroll.scroll_to_item(row, ScrollStrategy::Top);
        cx.notify();
    }
}

fn aligned_block_height(ours: &[String], theirs: &[String], choice: Choice) -> usize {
    let output_len = match choice {
        Choice::Ours => ours.len(),
        Choice::Theirs => theirs.len(),
        Choice::Both => ours.len() + theirs.len(),
        Choice::Open => 0,
    };
    1 + ours.len().max(theirs.len()).max(output_len)
}

/// Splits conflict-marker text into common segments and conflict blocks.
fn parse_conflict(content: &str) -> (Vec<Segment>, bool) {
    let mut segments: Vec<Segment> = Vec::new();
    let mut common: Vec<String> = Vec::new();
    let mut ours: Vec<String> = Vec::new();
    let mut theirs: Vec<String> = Vec::new();
    #[derive(PartialEq)]
    enum Phase {
        Common,
        Ours,
        Base,
        Theirs,
    }
    let mut phase = Phase::Common;
    let mut has = false;
    for line in content.lines() {
        let marker = line.strip_prefix("<<<<<<<").is_some();
        let base_marker = line.strip_prefix("|||||||").is_some();
        let sep = line.strip_prefix("=======").is_some() && line[7..].trim().is_empty();
        let end = line.strip_prefix(">>>>>>>").is_some();
        match phase {
            Phase::Common if marker => {
                if !common.is_empty() {
                    segments.push(Segment::Common(std::mem::take(&mut common)));
                }
                ours.clear();
                theirs.clear();
                phase = Phase::Ours;
                has = true;
            }
            Phase::Ours if base_marker => phase = Phase::Base,
            Phase::Base if sep => phase = Phase::Theirs,
            Phase::Ours if sep => phase = Phase::Theirs,
            Phase::Theirs if end => {
                segments.push(Segment::Conflict {
                    ours: std::mem::take(&mut ours),
                    theirs: std::mem::take(&mut theirs),
                });
                phase = Phase::Common;
            }
            Phase::Common => common.push(line.to_string()),
            Phase::Ours => ours.push(line.to_string()),
            Phase::Base => {}
            Phase::Theirs => theirs.push(line.to_string()),
        }
    }
    if phase != Phase::Common {
        // Unterminated block: keep whatever was collected as a conflict.
        segments.push(Segment::Conflict { ours, theirs });
    } else if !common.is_empty() {
        segments.push(Segment::Common(common));
    }
    (segments, has)
}

struct ConflictSnap {
    ours_rows: Rc<Vec<PaneRow>>,
    theirs_rows: Rc<Vec<PaneRow>>,
    output_rows: Rc<Vec<PaneRow>>,
    choices: Rc<Vec<Choice>>,
    segments: Arc<[Segment]>,
    ours_label: String,
    theirs_label: String,
    theme: Theme,
    scale: f32,
    entity: Entity<ConflictView>,
}

fn build_rows(snap: &ConflictSnap) -> (Vec<PaneRow>, Vec<PaneRow>, Vec<PaneRow>) {
    let mut ours_rows: Vec<PaneRow> = Vec::new();
    let mut theirs_rows: Vec<PaneRow> = Vec::new();
    let mut output_rows: Vec<PaneRow> = Vec::new();
    let mut block = 0usize;
    for segment in snap.segments.iter() {
        match segment {
            Segment::Common(lines) => {
                for line in lines {
                    ours_rows.push(PaneRow::Common(line.clone()));
                    theirs_rows.push(PaneRow::Common(line.clone()));
                    output_rows.push(PaneRow::Common(line.clone()));
                }
            }
            Segment::Conflict { ours, theirs } => {
                let choice = snap.choices.get(block).copied().unwrap_or(Choice::Open);
                ours_rows.push(PaneRow::Banner { block });
                theirs_rows.push(PaneRow::Banner { block });
                output_rows.push(PaneRow::Banner { block });
                let output_lines: Vec<&String> = match choice {
                    Choice::Ours => ours.iter().collect(),
                    Choice::Theirs => theirs.iter().collect(),
                    Choice::Both => ours.iter().chain(theirs.iter()).collect(),
                    Choice::Open => Vec::new(),
                };
                let height = aligned_block_height(ours, theirs, choice) - 1;
                for i in 0..height {
                    ours_rows.push(ours.get(i).map(|l| PaneRow::Line(l.clone())).unwrap_or(PaneRow::Empty));
                    theirs_rows.push(theirs.get(i).map(|l| PaneRow::Line(l.clone())).unwrap_or(PaneRow::Empty));
                    output_rows.push(output_lines.get(i).map(|l| PaneRow::Line((*l).clone())).unwrap_or(PaneRow::Empty));
                }
                block += 1;
            }
        }
    }
    (ours_rows, theirs_rows, output_rows)
}

impl Render for ConflictView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::active(cx);
        let ui_snap = self.ui.read(cx).clone();
        let scale = (ui_snap.font_size as f32 / 14.0) * (ui_snap.zoom as f32 / 100.0);
        let Some(req) = self.request.clone() else {
            return div().into_any_element();
        };
        let right_offset = crate::views::panel_layout::right_panel_width(window, &ui_snap) + 12.0;
        let fullscreen = self.fullscreen;
        let (folder, name) = match req.file.rsplit_once('/') {
            Some((dir, file)) => (format!("{dir}/"), file.to_string()),
            None => (String::new(), req.file.clone()),
        };
        let blocks = self.block_count();
        let resolved = self.resolved_count();
        let current = if blocks == 0 { 0 } else { self.current_block.min(blocks - 1) };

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
                    .px(px(8.0))
                    .py(px(1.0))
                    .rounded_full()
                    .bg(theme::tint(theme.red, 0.16))
                    .text_size(px(11.0 * scale))
                    .text_color(theme.red)
                    .child("Conflict".to_string()),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(header_btn(cx, "conflict-prev", "lucide/arrow-up", &theme, move |view, _ev, _w, cx| {
                        let n = view.block_count();
                        if n > 0 {
                            let next = (view.current_block + n - 1) % n;
                            view.go_to_block(cx, next);
                        }
                    }))
                    .child(
                        div()
                            .text_size(px(11.0 * scale))
                            .text_color(theme.text_muted)
                            .child(if blocks == 0 {
                                "0 / 0".to_string()
                            } else {
                                format!("{} / {}", current + 1, blocks)
                            }),
                    )
                    .child(header_btn(cx, "conflict-next", "lucide/arrow-down", &theme, move |view, _ev, _w, cx| {
                        let n = view.block_count();
                        if n > 0 {
                            let next = (view.current_block + 1) % n;
                            view.go_to_block(cx, next);
                        }
                    })),
            )
            .child(header_btn(cx, "conflict-fullscreen", if fullscreen { "lucide/minimize" } else { "lucide/maximize" }, &theme, |view, _ev, _w, cx| view.toggle_fullscreen(cx)))
            .child(header_btn(cx, "conflict-close", "lucide/x", &theme, |view, _ev, _w, cx| view.close(cx)));

        let body: AnyElement = if self.loading {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.0 * scale))
                .text_color(theme.text_muted)
                .child("Loading conflict…".to_string())
                .into_any_element()
        } else if self.binary {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .text_size(px(13.0 * scale))
                .text_color(theme.text_secondary)
                .child("Binary file conflict — content cannot be merged".to_string())
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(footer_btn(cx, "conflict-keep-ours", &format!("Keep {}", self.ours_label), &theme, |view, _ev, _w, cx| view.keep_side(cx, "ours")))
                        .child(footer_btn(cx, "conflict-keep-theirs", &format!("Keep {}", self.theirs_label), &theme, |view, _ev, _w, cx| view.keep_side(cx, "theirs"))),
                )
                .into_any_element()
        } else if !self.has_markers {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .text_size(px(13.0 * scale))
                .text_color(theme.text_secondary)
                .child("No conflict markers in this file — it is still marked unmerged".to_string())
                .child(footer_btn(cx, "conflict-mark-resolved", "Mark resolved", &theme, |view, _ev, _w, cx| view.mark_resolved(cx)))
                .into_any_element()
        } else {
            let snap = Rc::new(ConflictSnap {
                ours_rows: Rc::new(Vec::new()),
                theirs_rows: Rc::new(Vec::new()),
                output_rows: Rc::new(Vec::new()),
                choices: Rc::new(self.choices.clone()),
                segments: self.segments.clone(),
                ours_label: self.ours_label.clone(),
                theirs_label: self.theirs_label.clone(),
                theme,
                scale,
                entity: cx.entity(),
            });
            let (ours_rows, theirs_rows, output_rows) = build_rows(&snap);
            let snap = Rc::new(ConflictSnap {
                ours_rows: Rc::new(ours_rows),
                theirs_rows: Rc::new(theirs_rows),
                output_rows: Rc::new(output_rows),
                choices: snap.choices.clone(),
                segments: snap.segments.clone(),
                ours_label: snap.ours_label.clone(),
                theirs_label: snap.theirs_label.clone(),
                theme: snap.theme,
                scale: snap.scale,
                entity: snap.entity.clone(),
            });
            let scroll = self.scroll.clone();
            let scroll2 = self.scroll.clone();
            let scroll3 = self.scroll.clone();
            let ours_snap = snap.clone();
            let theirs_snap = snap.clone();
            let output_snap = snap.clone();
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .bg(theme.diff_bg)
                        .border_r_1()
                        .border_color(theme.line_soft)
                        .child(pane_head(&theme, scale, "OURS", &snap.ours_label))
                        .child(
                            uniform_list("conflict-ours", snap.ours_rows.len(), move |range, _w, _cx| {
                                range
                                    .map(|idx| pane_row(&ours_snap, PaneSide::Ours, idx).into_any_element())
                                    .collect::<Vec<_>>()
                            })
                            .track_scroll(&scroll)
                            .w_full()
                            .h_full(),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .bg(theme.diff_bg)
                        .border_r_1()
                        .border_color(theme.line_soft)
                        .child(pane_head(&theme, scale, "OUTPUT", "resolved"))
                        .child(
                            uniform_list("conflict-output", snap.output_rows.len(), move |range, _w, _cx| {
                                range
                                    .map(|idx| pane_row(&output_snap, PaneSide::Output, idx).into_any_element())
                                    .collect::<Vec<_>>()
                            })
                            .track_scroll(&scroll2)
                            .w_full()
                            .h_full(),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .bg(theme.diff_bg)
                        .child(pane_head(&theme, scale, "THEIRS", &snap.theirs_label))
                        .child(
                            uniform_list("conflict-theirs", snap.theirs_rows.len(), move |range, _w, _cx| {
                                range
                                    .map(|idx| pane_row(&theirs_snap, PaneSide::Theirs, idx).into_any_element())
                                    .collect::<Vec<_>>()
                            })
                            .track_scroll(&scroll3)
                            .w_full()
                            .h_full(),
                        ),
                )
                .child(self.render_navigator(cx, &theme, scale, &snap))
                .into_any_element()
        };

        let mut footer = div()
            .h(px(44.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap_2()
            .flex_none()
            .border_t_1()
            .border_color(theme.line_soft);
        if blocks > 0 && resolved < blocks {
            let first_open = self
                .choices
                .iter()
                .position(|c| *c == Choice::Open)
                .unwrap_or(0);
            footer = footer.child(
                div()
                    .flex_1()
                    .text_size(px(11.0 * scale))
                    .text_color(theme.text_muted)
                    .child(format!("Conflict {} is still open", first_open + 1)),
            );
        } else {
            footer = footer.child(div().flex_1());
        }
        if !self.binary && self.has_markers {
            footer = footer
                .child(footer_btn(cx, "conflict-mark-resolved-footer", "Mark resolved", &theme, |view, _ev, _w, cx| view.mark_resolved(cx)))
                .child(save_btn(cx, &theme, scale, blocks > 0 && resolved == blocks));
        }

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
            .on_key_down(cx.listener(|view, ev: &KeyDownEvent, _w, cx| {
                if ev.keystroke.key == "escape" {
                    cx.stop_propagation();
                    view.close(cx);
                }
            }))
            .child(header)
            .child(body)
            .child(footer);
        let mut wrap = div().id("conflict-overlay").absolute().occlude().child(card);
        wrap = if fullscreen {
            wrap.left(px(8.0)).right(px(8.0)).top(px(8.0)).bottom(px(8.0))
        } else {
            wrap.left(px(8.0)).right(px(right_offset)).top(px(56.0)).bottom(px(8.0))
        };
        wrap.into_any_element()
    }
}

impl ConflictView {
    fn render_navigator(
        &self,
        cx: &mut Context<Self>,
        theme: &Theme,
        scale: f32,
        snap: &Rc<ConflictSnap>,
    ) -> Div {
        let blocks = self.block_count();
        let resolved = self.resolved_count();
        let mut nav = div()
            .w(px(220.0))
            .flex_none()
            .flex()
            .flex_col()
            .border_l_1()
            .border_color(theme.line_soft)
            .bg(theme.surface_0)
            .px(px(8.0))
            .py(px(8.0))
            .gap_2()
            .child(
                div()
                    .text_size(px(11.0 * scale))
                    .text_color(theme.text_muted)
                    .child(format!("{resolved} of {blocks} conflicts resolved")),
            )
            .child(
                div()
                    .flex()
                    .gap_1()
                    .child(footer_btn(cx, "conflict-all-ours", &format!("All {}", self.ours_label), theme, |view, _ev, _w, cx| view.take_all(cx, Choice::Ours)))
                    .child(footer_btn(cx, "conflict-all-theirs", &format!("All {}", self.theirs_label), theme, |view, _ev, _w, cx| view.take_all(cx, Choice::Theirs))),
            );
        // Output line ranges per block.
        let mut ranges: Vec<(usize, usize)> = Vec::new();
        {
            let mut line_no = 1usize;
            let mut block = 0usize;
            for segment in snap.segments.iter() {
                match segment {
                    Segment::Common(lines) => line_no += lines.len(),
                    Segment::Conflict { ours, theirs } => {
                        let choice = snap.choices.get(block).copied().unwrap_or(Choice::Open);
                        let n = match choice {
                            Choice::Ours => ours.len(),
                            Choice::Theirs => theirs.len(),
                            Choice::Both => ours.len() + theirs.len(),
                            Choice::Open => 0,
                        };
                        let start = line_no;
                        line_no += n;
                        ranges.push((start, line_no.saturating_sub(1).max(start)));
                        block += 1;
                    }
                }
            }
        }
        for block in 0..blocks {
            let choice = snap.choices[block];
            let (start, end) = ranges.get(block).copied().unwrap_or((0, 0));
            let chip_color = match choice {
                Choice::Open => theme.text_muted,
                Choice::Ours => theme.blue,
                Choice::Theirs => theme.pink,
                Choice::Both => theme.purple,
            };
            let is_current = block == self.current_block;
            let entity = snap.entity.clone();
            nav = nav.child(
                div()
                    .id(SharedString::from(format!("conflict-nav-{block}")))
                    .h(px(28.0))
                    .px(px(6.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .bg(if is_current {
                        theme.surface_selected
                    } else {
                        theme::with_alpha(theme.surface_0, 0.0)
                    })
                    .hover(move |style| style.bg(theme.surface_hover))
                    .on_click(move |_ev, _w, cx| {
                        let _ = entity.update(cx, |view, cx| view.go_to_block(cx, block));
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(11.0 * scale))
                            .text_color(theme.text_secondary)
                            .child(format!("Block {} · lines {}–{}", block + 1, start, end)),
                    )
                    .child({
                        let e = snap.entity.clone();
                        div()
                            .id(SharedString::from(format!("conflict-nav-chip-{block}")))
                            .px(px(7.0))
                            .py(px(1.0))
                            .rounded_full()
                            .bg(theme::tint(chip_color, 0.16))
                            .text_size(px(10.0 * scale))
                            .text_color(chip_color)
                            .cursor_pointer()
                            .on_click(move |_ev, _w, cx| {
                                cx.stop_propagation();
                                let _ = e.update(cx, |view, cx| view.cycle_choice(cx, block));
                            })
                            .child(choice.label().to_string())
                    }),
            );
        }
        nav
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum PaneSide {
    Ours,
    Output,
    Theirs,
}

fn pane_head(theme: &Theme, scale: f32, label: &str, sub: &str) -> Div {
    div()
        .h(px(26.0))
        .px(px(10.0))
        .flex()
        .items_center()
        .gap_2()
        .flex_none()
        .border_b_1()
        .border_color(theme.line_soft)
        .bg(theme.surface_0)
        .child(
            div()
                .text_size(px(10.0 * scale))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text_muted)
                .child(label.to_string()),
        )
        .child(
            div()
                .text_size(px(11.0 * scale))
                .text_color(theme.text_secondary)
                .child(sub.to_string()),
        )
}

fn pane_row(snap: &Rc<ConflictSnap>, side: PaneSide, idx: usize) -> Stateful<Div> {
    let theme = &snap.theme;
    let scale = snap.scale;
    let rows = match side {
        PaneSide::Ours => &snap.ours_rows,
        PaneSide::Output => &snap.output_rows,
        PaneSide::Theirs => &snap.theirs_rows,
    };
    let row = &rows[idx];
    let mut div_row = div()
        .id(SharedString::from(format!("conflict-{side:?}-{idx}")))
        .w_full()
        .h(px(ROW_H * scale))
        .flex()
        .items_center()
        .px(px(8.0))
        .font(theme.mono_font())
        .text_size(px(12.0 * scale));
    match row {
        PaneRow::Banner { block } => {
            let choice = snap.choices.get(*block).copied().unwrap_or(Choice::Open);
            let side_color = match side {
                PaneSide::Ours => theme.blue,
                PaneSide::Theirs => theme.pink,
                PaneSide::Output => theme.teal,
            };
            div_row = div_row
                .bg(theme.surface_2)
                .text_size(px(11.0 * scale))
                .text_color(theme.text_muted)
                .child(format!("Conflict {} · ", block + 1));
            match side {
                PaneSide::Ours => {
                    let label = if choice == Choice::Ours || choice == Choice::Both {
                        format!("Using {}", snap.ours_label)
                    } else {
                        format!("Use {}", snap.ours_label)
                    };
                    let e = snap.entity.clone();
                    let b = *block;
                    div_row = div_row.child(
                        div()
                            .id(SharedString::from(format!("conflict-use-ours-{b}")))
                            .px(px(8.0))
                            .py(px(1.0))
                            .rounded_full()
                            .bg(theme::tint(side_color, 0.16))
                            .text_color(side_color)
                            .cursor_pointer()
                            .on_click(move |_ev, _w, cx| {
                                cx.stop_propagation();
                                let _ = e.update(cx, |view, cx| view.set_choice(cx, b, Choice::Ours));
                            })
                            .child(label),
                    );
                }
                PaneSide::Theirs => {
                    let label = if choice == Choice::Theirs || choice == Choice::Both {
                        format!("Using {}", snap.theirs_label)
                    } else {
                        format!("Use {}", snap.theirs_label)
                    };
                    let e = snap.entity.clone();
                    let b = *block;
                    div_row = div_row.child(
                        div()
                            .id(SharedString::from(format!("conflict-use-theirs-{b}")))
                            .px(px(8.0))
                            .py(px(1.0))
                            .rounded_full()
                            .bg(theme::tint(side_color, 0.16))
                            .text_color(side_color)
                            .cursor_pointer()
                            .on_click(move |_ev, _w, cx| {
                                cx.stop_propagation();
                                let _ = e.update(cx, |view, cx| view.set_choice(cx, b, Choice::Theirs));
                            })
                            .child(label),
                    );
                }
                PaneSide::Output => {
                    div_row = div_row.child(
                        div()
                            .text_color(match choice {
                                Choice::Open => theme.text_muted,
                                Choice::Ours => theme.blue,
                                Choice::Theirs => theme.pink,
                                Choice::Both => theme.purple,
                            })
                            .child(match choice {
                                Choice::Open => "— pick a side —".to_string(),
                                Choice::Ours => snap.ours_label.clone(),
                                Choice::Theirs => snap.theirs_label.clone(),
                                Choice::Both => "both".to_string(),
                            }),
                    );
                }
            }
        }
        PaneRow::Common(text) => {
            div_row = div_row
                .text_color(theme.text_secondary)
                .child(div().overflow_hidden().whitespace_nowrap().child(text.clone()));
        }
        PaneRow::Line(text) => {
            let (bg, fg) = match side {
                PaneSide::Ours => (theme::tint(theme.blue, 0.08), theme.text),
                PaneSide::Theirs => (theme::tint(theme.pink, 0.08), theme.text),
                PaneSide::Output => (theme::with_alpha(theme.surface_0, 0.0), theme.text),
            };
            div_row = div_row
                .bg(bg)
                .text_color(fg)
                .child(div().overflow_hidden().whitespace_nowrap().child(text.replace('\t', "    ")));
        }
        PaneRow::Empty => {}
    }
    div_row
}

fn header_btn<F>(
    cx: &mut Context<ConflictView>,
    id: &str,
    icon_name: &'static str,
    theme: &Theme,
    on_click: F,
) -> Stateful<Div>
where
    F: Fn(&mut ConflictView, &ClickEvent, &mut Window, &mut Context<ConflictView>) + 'static,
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

fn footer_btn<F>(
    cx: &mut Context<ConflictView>,
    id: &str,
    label: &str,
    theme: &Theme,
    on_click: F,
) -> Stateful<Div>
where
    F: Fn(&mut ConflictView, &ClickEvent, &mut Window, &mut Context<ConflictView>) + 'static,
{
    div()
        .id(SharedString::from(id.to_string()))
        .h(px(28.0))
        .px(px(12.0))
        .rounded_full()
        .border_1()
        .border_color(theme.line)
        .bg(theme.surface_2)
        .flex()
        .items_center()
        .cursor_pointer()
        .hover(move |style| style.bg(theme.surface_hover))
        .on_click(cx.listener(on_click))
        .text_size(px(12.0))
        .text_color(theme.text)
        .child(label.to_string())
}

fn save_btn(cx: &mut Context<ConflictView>, theme: &Theme, scale: f32, enabled: bool) -> Stateful<Div> {
    let fg = if enabled { theme.canvas } else { theme.text_muted };
    div()
        .id("conflict-save")
        .h(px(28.0))
        .px(px(14.0))
        .rounded_full()
        .bg(if enabled { theme.teal } else { theme.surface_2 })
        .flex()
        .items_center()
        .gap_1()
        .cursor_pointer()
        .on_click(cx.listener(move |view, _ev, _w, cx| {
            if enabled {
                view.save(cx);
            }
        }))
        .text_size(px(12.0 * scale))
        .text_color(fg)
        .child(icon("lucide/save", 13.0, fg))
        .child("Save resolved".to_string())
}
