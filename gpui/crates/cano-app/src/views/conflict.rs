//! ConflictView overlay (ours | theirs over output + 220px navigator): block-level picking over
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
}

#[derive(Debug, Clone)]
enum Segment {
    Common(Vec<String>),
    Conflict { ours: Vec<String>, theirs: Vec<String> },
}

#[derive(Debug, Clone)]
enum PaneRow {
    Common { text: String, line_no: usize },
    Banner { block: usize },
    Line { text: String, block: usize, line_no: usize },
    Empty { block: usize },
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
                    let branch = view
                        .repos
                        .read(cx)
                        .active_tab()
                        .map(|t| t.branch.clone())
                        .filter(|b| !b.is_empty() && b != "HEAD (detached)");
                    view.ours_label = if state.merge_source.is_some() {
                        branch.unwrap_or_else(|| "HEAD".to_string())
                    } else {
                        "ours".to_string()
                    };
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
    choices: Rc<Vec<Choice>>,
    segments: Arc<[Segment]>,
    ours_label: String,
    theirs_label: String,
    current_block: usize,
    theme: Theme,
    scale: f32,
    entity: Entity<ConflictView>,
}

fn build_rows(snap: &ConflictSnap) -> (Vec<PaneRow>, Vec<PaneRow>) {
    let mut ours_rows: Vec<PaneRow> = Vec::new();
    let mut theirs_rows: Vec<PaneRow> = Vec::new();
    let mut block = 0usize;
    let mut ours_no = 1usize;
    let mut theirs_no = 1usize;
    for segment in snap.segments.iter() {
        match segment {
            Segment::Common(lines) => {
                for line in lines {
                    ours_rows.push(PaneRow::Common {
                        text: line.clone(),
                        line_no: ours_no,
                    });
                    ours_no += 1;
                    theirs_rows.push(PaneRow::Common {
                        text: line.clone(),
                        line_no: theirs_no,
                    });
                    theirs_no += 1;
                }
            }
            Segment::Conflict { ours, theirs } => {
                ours_rows.push(PaneRow::Banner { block });
                theirs_rows.push(PaneRow::Banner { block });
                let height = ours.len().max(theirs.len());
                for i in 0..height {
                    match ours.get(i) {
                        Some(line) => {
                            ours_rows.push(PaneRow::Line {
                                text: line.clone(),
                                block,
                                line_no: ours_no,
                            });
                            ours_no += 1;
                        }
                        None => ours_rows.push(PaneRow::Empty { block }),
                    }
                    match theirs.get(i) {
                        Some(line) => {
                            theirs_rows.push(PaneRow::Line {
                                text: line.clone(),
                                block,
                                line_no: theirs_no,
                            });
                            theirs_no += 1;
                        }
                        None => theirs_rows.push(PaneRow::Empty { block }),
                    }
                }
                block += 1;
            }
        }
    }
    (ours_rows, theirs_rows)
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
        let window_h = window.bounds().size.height.as_f32();
        let card_h = if fullscreen { window_h } else { (window_h - 12.0).max(0.0) };
        let (folder, name) = match req.file.rsplit_once('/') {
            Some((dir, file)) => (format!("{dir}/"), file.to_string()),
            None => (String::new(), req.file.clone()),
        };
        let blocks = self.block_count();
        let resolved = self.resolved_count();
        let unresolved = blocks.saturating_sub(resolved);
        let current = if blocks == 0 { 0 } else { self.current_block.min(blocks - 1) };

        let seg_pill = |theme: &Theme| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(3.0))
                .p(px(2.0))
                .rounded_full()
                .border_1()
                .border_color(theme.line_soft)
                .bg(theme::tint(theme.surface_hover, 0.45))
        };
        let show_mark_resolved = !self.loading && !self.binary && blocks == 0;
        let mut header = div()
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
                    .flex()
                    .flex_1()
                    .min_w(px(0.0))
                    .items_center()
                    .gap(px(4.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(13.0 * scale))
                    .child(div().flex_none().text_color(theme.text_muted).child(folder))
                    .child(
                        div()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .truncate()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(name),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .h(px(20.0))
                    .px(px(8.0))
                    .rounded_full()
                    .bg(theme::tint(theme.orange, 0.16))
                    .flex()
                    .items_center()
                    .text_size(px(11.0 * scale))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.orange)
                    .child("Conflict".to_string()),
            )
            .child(
                seg_pill(&theme)
                    .child(header_btn(
                        cx,
                        "conflict-prev",
                        "lucide/arrow-up",
                        false,
                        &theme,
                        move |view, _ev, _w, cx| {
                            let n = view.block_count();
                            if n > 0 {
                                let next = (view.current_block + n - 1) % n;
                                view.go_to_block(cx, next);
                            }
                        },
                    ))
                    .child(
                        div()
                            .min_w(px(34.0))
                            .px(px(6.0))
                            .py(px(2.0))
                            .text_center()
                            .text_size(px(11.0 * scale))
                            .text_color(theme.text_muted)
                            .when(blocks == 0, |c| c.opacity(0.45))
                            .child(if blocks == 0 {
                                "0 / 0".to_string()
                            } else {
                                format!("{} / {}", current + 1, blocks)
                            }),
                    )
                    .child(header_btn(
                        cx,
                        "conflict-next",
                        "lucide/arrow-down",
                        false,
                        &theme,
                        move |view, _ev, _w, cx| {
                            let n = view.block_count();
                            if n > 0 {
                                let next = (view.current_block + 1) % n;
                                view.go_to_block(cx, next);
                            }
                        },
                    )),
            );
        if show_mark_resolved {
            header = header.child(detail_btn(
                cx,
                "conflict-mark-resolved",
                "Mark resolved",
                &theme,
                |view, _ev, _w, cx| view.mark_resolved(cx),
            ));
        }
        header = header.child(
            seg_pill(&theme)
                .child(header_btn(
                    cx,
                    "conflict-fullscreen",
                    if fullscreen { "lucide/minimize" } else { "lucide/maximize" },
                    false,
                    &theme,
                    |view, _ev, _w, cx| view.toggle_fullscreen(cx),
                ))
                .child(header_btn(
                    cx,
                    "conflict-close",
                    "lucide/x",
                    true,
                    &theme,
                    |view, _ev, _w, cx| view.close(cx),
                )),
        );

        let has_blocks = !self.loading && !self.binary && self.has_markers && blocks > 0;
        let footer_h = if has_blocks { 52.0 } else { 0.0 };
        let body_h = (card_h - 38.0 - footer_h).max(0.0);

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
                .gap(px(12.0))
                .text_size(px(13.0 * scale))
                .text_color(theme.text_muted)
                .child("Binary file conflict — content cannot be merged".to_string())
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(detail_btn(
                            cx,
                            "conflict-keep-ours",
                            &format!("Keep {}", self.ours_label),
                            &theme,
                            |view, _ev, _w, cx| view.keep_side(cx, "ours"),
                        ))
                        .child(detail_btn(
                            cx,
                            "conflict-keep-theirs",
                            &format!("Keep {}", self.theirs_label),
                            &theme,
                            |view, _ev, _w, cx| view.keep_side(cx, "theirs"),
                        )),
                )
                .into_any_element()
        } else if !self.has_markers || blocks == 0 {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .text_size(px(13.0 * scale))
                .text_color(theme.text_muted)
                .child("No conflict markers in this file — it is still marked unmerged".to_string())
                .child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .child(detail_btn(
                            cx,
                            "conflict-keep-ours",
                            &format!("Keep {}", self.ours_label),
                            &theme,
                            |view, _ev, _w, cx| view.keep_side(cx, "ours"),
                        ))
                        .child(detail_btn(
                            cx,
                            "conflict-keep-theirs",
                            &format!("Keep {}", self.theirs_label),
                            &theme,
                            |view, _ev, _w, cx| view.keep_side(cx, "theirs"),
                        )),
                )
                .into_any_element()
        } else {
            let snap = Rc::new(ConflictSnap {
                ours_rows: Rc::new(Vec::new()),
                theirs_rows: Rc::new(Vec::new()),
                choices: Rc::new(self.choices.clone()),
                segments: self.segments.clone(),
                ours_label: self.ours_label.clone(),
                theirs_label: self.theirs_label.clone(),
                current_block: current,
                theme,
                scale,
                entity: cx.entity(),
            });
            let (ours_rows, theirs_rows) = build_rows(&snap);
            let snap = Rc::new(ConflictSnap {
                ours_rows: Rc::new(ours_rows),
                theirs_rows: Rc::new(theirs_rows),
                choices: snap.choices.clone(),
                segments: snap.segments.clone(),
                ours_label: snap.ours_label.clone(),
                theirs_label: snap.theirs_label.clone(),
                current_block: snap.current_block,
                theme: snap.theme,
                scale: snap.scale,
                entity: snap.entity.clone(),
            });
            let ours_scroll = self.scroll.clone();
            let theirs_scroll = self.scroll.clone();
            let ours_snap = snap.clone();
            let theirs_snap = snap.clone();
            let panes = div()
                .flex_1()
                .min_h_0()
                .flex()
                .gap(px(1.0))
                .bg(theme.line_soft)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .bg(theme.diff_bg)
                        .child(side_pane_head(&theme, scale, "OURS", &snap.ours_label, theme.blue))
                        .child(
                            uniform_list("conflict-ours", snap.ours_rows.len(), move |range, _w, _cx| {
                                range
                                    .map(|idx| pane_row(&ours_snap, PaneSide::Ours, idx).into_any_element())
                                    .collect::<Vec<_>>()
                            })
                            .track_scroll(&ours_scroll)
                            .w_full()
                            .h_full(),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .bg(theme.diff_bg)
                        .child(side_pane_head(&theme, scale, "THEIRS", &snap.theirs_label, theme.pink))
                        .child(
                            uniform_list("conflict-theirs", snap.theirs_rows.len(), move |range, _w, _cx| {
                                range
                                    .map(|idx| pane_row(&theirs_snap, PaneSide::Theirs, idx).into_any_element())
                                    .collect::<Vec<_>>()
                            })
                            .track_scroll(&theirs_scroll)
                            .w_full()
                            .h_full(),
                        ),
                );
            let splitter = div()
                .h(px(7.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme.surface_0)
                .border_t_1()
                .border_b_1()
                .border_color(theme.line_soft)
                .child(div().w(px(36.0)).h(px(3.0)).rounded_full().bg(theme.line));
            let pct = ui_snap.conflict_output_height.clamp(10.0, 80.0);
            let output_h = (body_h * pct / 100.0)
                .max(60.0)
                .min((body_h - 80.0).max(60.0));
            let output_head = output_pane_head(&theme, scale, unresolved);
            let output_rows = build_output_rows(&snap);
            let output_pane = div()
                .flex_none()
                .h(px(output_h))
                .min_h_0()
                .flex()
                .flex_col()
                .overflow_hidden()
                .bg(theme.diff_bg)
                .child(output_head)
                .child(
                    div()
                        .id("conflict-output-body")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .children(output_rows),
                );
            let conflict_work = div()
                .flex_1()
                .min_w(px(0.0))
                .min_h_0()
                .flex()
                .flex_col()
                .child(panes)
                .child(splitter)
                .child(output_pane);
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(conflict_work)
                .child(self.render_navigator(cx, &theme, scale, &snap))
                .into_any_element()
        };

        let footer = if has_blocks {
            let hint = if unresolved > 0 {
                let open = self
                    .choices
                    .iter()
                    .position(|c| *c == Choice::Open)
                    .unwrap_or(0);
                if unresolved == 1 {
                    format!("Pick a side for conflict {}", open + 1)
                } else {
                    format!("{unresolved} conflicts still open")
                }
            } else {
                String::new()
            };
            let mut footer = div()
                .h(px(52.0))
                .px(px(12.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_none()
                .bg(theme.surface_0)
                .border_t_1()
                .border_color(theme.line_soft)
                .child(footer_btn(
                    "conflict-reset",
                    "lucide/rotate-ccw",
                    "Reset",
                    &theme,
                    scale,
                    false,
                ))
                .child(
                    footer_btn(
                        "conflict-edit-manual",
                        "lucide/pencil",
                        "Edit manually",
                        &theme,
                        scale,
                        true,
                    )
                    .on_click(cx.listener(|view, _ev, _w, cx| {
                        view.feedback.update(cx, |feedback, cx| {
                            feedback.notify(
                                "Manual output editing is not available in this build".to_string(),
                                Some(ToastKind::Info),
                            );
                            cx.notify();
                        });
                    })),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .text_size(px(12.0 * scale))
                        .text_color(theme.text_secondary)
                        .child(
                            div()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child(resolved.to_string()),
                        )
                        .child(format!("of {blocks} resolved")),
                )
                .child(div().flex_1());
            if !hint.is_empty() {
                footer = footer.child(
                    div()
                        .flex_none()
                        .text_size(px(11.0 * scale))
                        .text_color(theme.text_muted)
                        .child(hint),
                );
            }
            footer.child(save_btn(cx, &theme, scale, unresolved == 0))
        } else {
            div()
        };

        let mut card = div()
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
            .on_key_down(cx.listener(|view, ev: &KeyDownEvent, _w, cx| {
                if ev.keystroke.key == "escape" {
                    cx.stop_propagation();
                    view.close(cx);
                }
            }))
            .child(header)
            .child(body);
        if has_blocks {
            card = card.child(footer);
        }
        let mut wrap = div().id("conflict-overlay").absolute().occlude().child(card);
        wrap = if fullscreen {
            wrap.left(px(0.0)).right(px(0.0)).top(px(0.0)).bottom(px(0.0))
        } else {
            wrap.left(px(6.0)).right(px(right_offset)).top(px(6.0)).bottom(px(6.0))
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
        let pct = if blocks > 0 {
            resolved as f32 / blocks as f32
        } else {
            1.0
        };
        // Per block: start line in the ours version + counts on both sides.
        let mut ranges: Vec<(usize, usize, usize)> = Vec::new();
        {
            let mut ours_line = 1usize;
            for segment in snap.segments.iter() {
                match segment {
                    Segment::Common(lines) => ours_line += lines.len(),
                    Segment::Conflict { ours, theirs } => {
                        ranges.push((ours_line, ours.len(), theirs.len()));
                        ours_line += ours.len();
                    }
                }
            }
        }
        let all_ours = !self.choices.is_empty()
            && self
                .choices
                .iter()
                .all(|c| *c == Choice::Ours || *c == Choice::Both);
        let all_theirs = !self.choices.is_empty()
            && self
                .choices
                .iter()
                .all(|c| *c == Choice::Theirs || *c == Choice::Both);
        let nav = div()
            .w(px(220.0))
            .flex_none()
            .h_full()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(theme.surface_0)
            .border_l_1()
            .border_color(theme.line_soft)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .px(px(14.0))
                    .pt(px(14.0))
                    .pb(px(12.0))
                    .border_b_1()
                    .border_color(theme.line_soft)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(11.0 * scale))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(theme.text_muted)
                                    .child("CONFLICTS".to_string()),
                            )
                            .child(div().flex_1())
                            .child(
                                div()
                                    .flex_none()
                                    .flex()
                                    .items_baseline()
                                    .gap(px(4.0))
                                    .text_size(px(12.0 * scale))
                                    .text_color(theme.text_secondary)
                                    .child(
                                        div()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(theme.text)
                                            .child(resolved.to_string()),
                                    )
                                    .child(format!("of {blocks} done")),
                            ),
                    )
                    .child(
                        div()
                            .h(px(5.0))
                            .w_full()
                            .rounded_full()
                            .bg(theme.surface_3)
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(px(191.0 * pct))
                                    .rounded_full()
                                    .bg(theme.green),
                            ),
                    ),
            );
        let mut nav_list = div()
            .id("conflict-nav-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .p(px(8.0));
        for block in 0..blocks {
            let choice = snap.choices[block];
            let (start, ours_n, theirs_n) = ranges.get(block).copied().unwrap_or((1, 0, 0));
            let range_label = if ours_n > 0 {
                if ours_n == 1 {
                    format!("Line {start}")
                } else {
                    format!("Lines {start}-{}", start + ours_n - 1)
                }
            } else if theirs_n > 0 {
                if theirs_n == 1 {
                    "Line 1".to_string()
                } else {
                    format!("Lines 1-{theirs_n}")
                }
            } else {
                "No lines".to_string()
            };
            let sizes = format!("{ours_n} → {theirs_n} lines");
            let is_current = block == self.current_block;
            let (chip_label, chip_color, chip_bg) = match choice {
                Choice::Ours => (
                    snap.ours_label.clone(),
                    theme.blue,
                    theme::tint(theme.blue, 0.16),
                ),
                Choice::Theirs => (
                    snap.theirs_label.clone(),
                    theme.pink,
                    theme::tint(theme.pink, 0.16),
                ),
                Choice::Both => ("both".to_string(), theme.text, theme::tint(theme.purple, 0.16)),
                Choice::Open => ("open".to_string(), theme.orange, theme::tint(theme.orange, 0.16)),
            };
            let entity = snap.entity.clone();
            let use_color = if is_current {
                theme.teal
            } else {
                theme::with_alpha(theme.teal, 0.0)
            };
            nav_list = nav_list.child(
                div()
                    .id(SharedString::from(format!("conflict-nav-{block}")))
                    .min_h(px(44.0))
                    .px(px(10.0))
                    .rounded(px(8.0))
                    .border_r_1()
                    .border_color(use_color)
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .flex_none()
                    .cursor_pointer()
                    .bg(if is_current {
                        theme.surface_selected
                    } else {
                        theme::with_alpha(theme.surface_0, 0.0)
                    })
                    .when(!is_current, |item| {
                        item.hover(move |style| style.bg(theme.surface_hover))
                    })
                    .on_click(move |_ev, _w, cx| {
                        let _ = entity.update(cx, |view, cx| view.go_to_block(cx, block));
                    })
                    .child(
                        div()
                            .size(px(22.0))
                            .flex_none()
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(11.0 * scale))
                            .font_weight(gpui::FontWeight::BOLD)
                            .when(choice == Choice::Open, |num| {
                                num.border_1()
                                    .border_color(theme.orange)
                                    .text_color(theme.orange)
                            })
                            .when(choice != Choice::Open, |num| {
                                num.bg(theme::tint(theme.green, 0.18))
                                    .text_color(theme.green)
                            })
                            .child((block + 1).to_string()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(12.0 * scale))
                                    .text_color(theme.text)
                                    .child(range_label),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0 * scale))
                                    .text_color(theme.text_muted)
                                    .child(sizes),
                            ),
                    )
                    .child({
                        let e = snap.entity.clone();
                        div()
                            .id(SharedString::from(format!("conflict-nav-chip-{block}")))
                            .flex_none()
                            .max_w(px(84.0))
                            .h(px(20.0))
                            .px(px(8.0))
                            .rounded_full()
                            .bg(chip_bg)
                            .flex()
                            .items_center()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(11.0 * scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(chip_color)
                            .cursor_pointer()
                            .on_click(move |_ev, _w, cx| {
                                cx.stop_propagation();
                                let _ = e.update(cx, |view, cx| view.cycle_choice(cx, block));
                            })
                            .child(chip_label)
                    }),
            );
        }
        nav.child(nav_list)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .px(px(14.0))
                    .py(px(12.0))
                    .border_t_1()
                    .border_color(theme.line_soft)
                    .child(
                        div()
                            .text_size(px(11.0 * scale))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(theme.text_muted)
                            .child("WHOLE FILE".to_string()),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .child(take_all_btn(
                                cx,
                                "conflict-all-ours",
                                &format!("All {}", self.ours_label),
                                theme.blue,
                                all_ours,
                                scale,
                                |view, _ev, _w, cx| view.take_all(cx, Choice::Ours),
                            ))
                            .child(take_all_btn(
                                cx,
                                "conflict-all-theirs",
                                &format!("All {}", self.theirs_label),
                                theme.pink,
                                all_theirs,
                                scale,
                                |view, _ev, _w, cx| view.take_all(cx, Choice::Theirs),
                            )),
                    ),
            )
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum PaneSide {
    Ours,
    Theirs,
}

fn side_pane_head(theme: &Theme, scale: f32, title: &str, label: &str, side_color: gpui::Hsla) -> Div {
    div()
        .h(px(34.0))
        .px(px(12.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .flex_none()
        .bg(theme.surface_0)
        .border_b_1()
        .border_color(theme.line_soft)
        .child(div().size(px(8.0)).flex_none().rounded_full().bg(side_color))
        .child(
            div()
                .flex_none()
                .text_size(px(11.0 * scale))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(side_color)
                .child(title.to_string()),
        )
        .child(
            div()
                .flex_initial()
                .min_w(px(0.0))
                .max_w(px(240.0))
                .h(px(22.0))
                .px(px(9.0))
                .rounded_full()
                .bg(theme::tint(side_color, 0.14))
                .flex()
                .items_center()
                .overflow_hidden()
                .whitespace_nowrap()
                .font(theme.mono_font())
                .text_size(px(12.0 * scale))
                .text_color(side_color)
                .child(label.to_string()),
        )
}

fn output_pane_head(theme: &Theme, scale: f32, unresolved: usize) -> Div {
    let (chip_label, chip_color, chip_bg) = if unresolved > 0 {
        (
            format!("{unresolved} unresolved"),
            theme.orange,
            theme::tint(theme.orange, 0.16),
        )
    } else {
        (
            "all picked".to_string(),
            theme.green,
            theme::tint(theme.green, 0.16),
        )
    };
    div()
        .h(px(34.0))
        .px(px(12.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .flex_none()
        .bg(theme.surface_0)
        .border_b_1()
        .border_color(theme.line_soft)
        .child(div().size(px(8.0)).flex_none().rounded_full().bg(theme.green))
        .child(
            div()
                .flex_none()
                .text_size(px(11.0 * scale))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(theme.text)
                .child("OUTPUT".to_string()),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_size(px(12.0 * scale))
                .text_color(theme.text_muted)
                .child("merged result · colour shows which side a line came from"),
        )
        .child(
            div()
                .flex_none()
                .h(px(20.0))
                .px(px(8.0))
                .rounded_full()
                .bg(chip_bg)
                .flex()
                .items_center()
                .text_size(px(11.0 * scale))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(chip_color)
                .child(chip_label),
        )
}

fn line_no_cell(theme: &Theme, scale: f32, line_no: usize) -> Div {
    div()
        .w(px(35.0 * scale))
        .flex_none()
        .h_full()
        .flex()
        .items_center()
        .justify_end()
        .pr(px(7.0))
        .border_r_1()
        .border_color(theme.line_soft)
        .bg(theme.diff_bg)
        .text_right()
        .text_size(px(10.0 * scale))
        .text_color(theme.text_muted)
        .child(line_no.to_string())
}

fn pane_row(snap: &Rc<ConflictSnap>, side: PaneSide, idx: usize) -> Stateful<Div> {
    let theme = &snap.theme;
    let scale = snap.scale;
    let rows = match side {
        PaneSide::Ours => &snap.ours_rows,
        PaneSide::Theirs => &snap.theirs_rows,
    };
    let row = &rows[idx];
    let side_color = match side {
        PaneSide::Ours => theme.blue,
        PaneSide::Theirs => theme.pink,
    };
    let row_h = match row {
        PaneRow::Banner { .. } => 26.0,
        _ => ROW_H,
    };
    let base = div()
        .id(SharedString::from(format!("conflict-{side:?}-{idx}")))
        .w_full()
        .h(px(row_h * scale))
        .flex()
        .items_center()
        .font(theme.mono_font())
        .text_size(px(12.0 * scale));
    match row {
        PaneRow::Banner { block } => {
            let choice = snap.choices.get(*block).copied().unwrap_or(Choice::Open);
            let settled = choice != Choice::Open;
            let bar_color = if settled { side_color } else { theme.orange };
            let bg = if settled {
                theme::mix(theme.diff_bg, side_color, 0.14)
            } else {
                theme::mix(theme.diff_bg, theme.orange, 0.10)
            };
            let active = match side {
                PaneSide::Ours => choice == Choice::Ours || choice == Choice::Both,
                PaneSide::Theirs => choice == Choice::Theirs || choice == Choice::Both,
            };
            let label = match side {
                PaneSide::Ours => snap.ours_label.clone(),
                PaneSide::Theirs => snap.theirs_label.clone(),
            };
            let line_count = match side {
                PaneSide::Ours => snap
                    .segments
                    .iter()
                    .filter_map(|s| match s {
                        Segment::Conflict { ours, .. } => Some(ours.len()),
                        _ => None,
                    })
                    .nth(*block)
                    .unwrap_or(0),
                PaneSide::Theirs => snap
                    .segments
                    .iter()
                    .filter_map(|s| match s {
                        Segment::Conflict { theirs, .. } => Some(theirs.len()),
                        _ => None,
                    })
                    .nth(*block)
                    .unwrap_or(0),
            };
            let is_current = *block == snap.current_block;
            let entity = snap.entity.clone();
            let b = *block;
            let target_choice = match side {
                PaneSide::Ours => Choice::Ours,
                PaneSide::Theirs => Choice::Theirs,
            };
            let use_id = match side {
                PaneSide::Ours => format!("conflict-use-ours-{b}"),
                PaneSide::Theirs => format!("conflict-use-theirs-{b}"),
            };
            let use_fg = if active { theme.surface_0 } else { side_color };
            let banner = base
                .bg(bg)
                .when(is_current, |banner| {
                    banner
                        .border_1()
                        .border_color(theme::tint(theme.teal, 0.7))
                })
                .child(div().w(px(2.0)).h_full().flex_none().bg(bar_color))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .h_full()
                        .px(px(8.0))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .font(theme.ui_font())
                        .text_size(px(11.0 * scale))
                        .child(if settled {
                            icon("lucide/check", 12.0, theme.green).into_any_element()
                        } else {
                            div()
                                .size(px(7.0))
                                .rounded_full()
                                .bg(theme.orange)
                                .flex_none()
                                .into_any_element()
                        })
                        .child(
                            div()
                                .flex_none()
                                .text_color(if is_current {
                                    theme.text
                                } else {
                                    theme.text_secondary
                                })
                                .child(format!(
                                    "Conflict {} · {} {}",
                                    b + 1,
                                    line_count,
                                    if line_count == 1 { "line" } else { "lines" }
                                )),
                        )
                        .child(div().flex_1())
                        .child(
                            div()
                                .id(SharedString::from(use_id))
                                .h(px(20.0))
                                .px(px(9.0))
                                .rounded_full()
                                .border_1()
                                .border_color(if active {
                                    theme::with_alpha(side_color, 0.0)
                                } else {
                                    theme::tint(side_color, 0.6)
                                })
                                .when(active, |btn| btn.bg(side_color))
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .cursor_pointer()
                                .when(!active, |btn| {
                                    btn.hover(move |style| style.bg(theme::tint(side_color, 0.16)))
                                })
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(use_fg)
                                .on_click(move |_ev, _w, cx| {
                                    cx.stop_propagation();
                                    let _ = entity
                                        .update(cx, |view, cx| view.set_choice(cx, b, target_choice));
                                })
                                .when(active, |btn| {
                                    btn.child(icon("lucide/check", 11.0, theme.surface_0))
                                })
                                .child(format!(
                                    "{} {}",
                                    if active { "Using" } else { "Use" },
                                    label
                                )),
                        ),
                );
            banner
        }
        PaneRow::Common { text, line_no } => base
            .child(line_no_cell(theme, scale, *line_no))
            .child(div().w(px(20.0 * scale)).flex_none())
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .pr(px(12.0))
                    .text_color(theme.text_secondary)
                    .child(text.replace('\t', "    ")),
            ),
        PaneRow::Line {
            text,
            block,
            line_no,
        } => {
            let choice = snap.choices.get(*block).copied().unwrap_or(Choice::Open);
            let picked = match side {
                PaneSide::Ours => choice == Choice::Ours || choice == Choice::Both,
                PaneSide::Theirs => choice == Choice::Theirs || choice == Choice::Both,
            };
            let settled = choice != Choice::Open;
            let is_current = *block == snap.current_block;
            let bg = if picked {
                theme::tint(side_color, 0.16)
            } else if is_current {
                theme::tint(side_color, 0.12)
            } else {
                theme::tint(side_color, 0.07)
            };
            let bar = if settled { side_color } else { theme.orange };
            let fg = if settled && !picked {
                theme::with_alpha(theme.text, 0.45)
            } else {
                theme.text
            };
            let show_check = picked || is_current;
            base.bg(bg)
                .child(div().w(px(2.0)).h_full().flex_none().bg(bar))
                .child(line_no_cell(theme, scale, *line_no))
                .child(
                    div()
                        .w(px(20.0 * scale))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(show_check, |gutter| {
                            gutter.child(
                                div()
                                    .size(px(14.0))
                                    .rounded(px(4.0))
                                    .border_1()
                                    .border_color(if picked {
                                        side_color
                                    } else {
                                        theme.line
                                    })
                                    .bg(if picked {
                                        side_color
                                    } else {
                                        theme.surface_2
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(picked, |box_el| {
                                        box_el.child(icon("lucide/check", 10.0, theme.surface_0))
                                    }),
                            )
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .pr(px(12.0))
                        .text_color(fg)
                        .child(text.replace('\t', "    ")),
                )
        }
        PaneRow::Empty { block } => {
            let choice = snap.choices.get(*block).copied().unwrap_or(Choice::Open);
            let settled = choice != Choice::Open;
            let bar = if settled { side_color } else { theme.orange };
            base.child(div().w(px(2.0)).h_full().flex_none().bg(bar))
        }
    }
}

fn build_output_rows(snap: &Rc<ConflictSnap>) -> Vec<AnyElement> {
    let theme = &snap.theme;
    let scale = snap.scale;
    let mut rows: Vec<AnyElement> = Vec::new();
    let mut line_no = 1usize;
    let mut block = 0usize;
    for segment in snap.segments.iter() {
        match segment {
            Segment::Common(lines) => {
                for line in lines {
                    rows.push(output_line(theme, scale, line_no, line, None, false));
                    line_no += 1;
                }
            }
            Segment::Conflict { ours, theirs } => {
                let choice = snap.choices.get(block).copied().unwrap_or(Choice::Open);
                let current = block == snap.current_block;
                match choice {
                    Choice::Open => {
                        rows.push(output_gap(snap, block, ours.len(), theirs.len()));
                    }
                    Choice::Ours => {
                        for line in ours {
                            rows.push(output_line(
                                theme,
                                scale,
                                line_no,
                                line,
                                Some(Choice::Ours),
                                current,
                            ));
                            line_no += 1;
                        }
                    }
                    Choice::Theirs => {
                        for line in theirs {
                            rows.push(output_line(
                                theme,
                                scale,
                                line_no,
                                line,
                                Some(Choice::Theirs),
                                current,
                            ));
                            line_no += 1;
                        }
                    }
                    Choice::Both => {
                        for line in ours {
                            rows.push(output_line(
                                theme,
                                scale,
                                line_no,
                                line,
                                Some(Choice::Ours),
                                current,
                            ));
                            line_no += 1;
                        }
                        for line in theirs {
                            rows.push(output_line(
                                theme,
                                scale,
                                line_no,
                                line,
                                Some(Choice::Theirs),
                                current,
                            ));
                            line_no += 1;
                        }
                    }
                }
                block += 1;
            }
        }
    }
    rows
}

fn output_line(
    theme: &Theme,
    scale: f32,
    line_no: usize,
    text: &str,
    side: Option<Choice>,
    current: bool,
) -> AnyElement {
    let (bg, bar) = match side {
        Some(Choice::Ours) => (
            theme::tint(theme.blue, if current { 0.14 } else { 0.07 }),
            theme.blue,
        ),
        Some(Choice::Theirs) => (
            theme::tint(theme.pink, if current { 0.14 } else { 0.07 }),
            theme.pink,
        ),
        _ => (
            theme::with_alpha(theme.diff_bg, 0.0),
            theme::with_alpha(theme.diff_bg, 0.0),
        ),
    };
    let mut row = div()
        .h(px(ROW_H * scale))
        .w_full()
        .flex()
        .items_center()
        .flex_none()
        .bg(bg)
        .font(theme.mono_font())
        .text_size(px(12.0 * scale));
    if side.is_some() {
        row = row.child(div().w(px(2.0)).h_full().flex_none().bg(bar));
    }
    row.child(line_no_cell(theme, scale, line_no).opacity(0.75))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .pl(px(10.0))
                .pr(px(12.0))
                .text_color(theme.text)
                .child(text.replace('\t', "    ")),
        )
        .into_any_element()
}

fn output_gap(snap: &Rc<ConflictSnap>, block: usize, ours_n: usize, theirs_n: usize) -> AnyElement {
    let theme = &snap.theme;
    let scale = snap.scale;
    let is_current = block == snap.current_block;
    let bg = if is_current {
        theme::tint(theme.orange, 0.12)
    } else {
        theme::tint(theme.orange, 0.07)
    };
    let hidden = ours_n + theirs_n;
    let entity = snap.entity.clone();
    let make_btn = |id: String, label: String, color: gpui::Hsla, choice: Choice| {
        let e = snap.entity.clone();
        div()
            .id(SharedString::from(id))
            .h(px(24.0))
            .px(px(12.0))
            .rounded_full()
            .flex()
            .items_center()
            .cursor_pointer()
            .text_size(px(12.0 * scale))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(color)
            .hover(move |style| style.bg(theme.surface_hover))
            .on_click(move |_ev, _w, cx: &mut gpui::App| {
                cx.stop_propagation();
                let _ = e.update(cx, |view, cx| view.set_choice(cx, block, choice));
            })
            .child(label)
    };
    div()
        .id(SharedString::from(format!("conflict-gap-{block}")))
        .h(px(64.0))
        .w_full()
        .flex_none()
        .px(px(12.0))
        .pl(px(40.0))
        .py(px(6.0))
        .cursor_pointer()
        .on_click(move |_ev, _w, cx| {
            let _ = entity.update(cx, |view, cx| view.go_to_block(cx, block));
        })
        .child(
            div()
                .h_full()
                .flex()
                .items_center()
                .gap(px(10.0))
                .pl(px(12.0))
                .pr(px(8.0))
                .rounded(px(12.0))
                .bg(bg)
                .border_1()
                .border_color(theme::tint(theme.orange, 0.55))
                .child(icon("lucide/alert-triangle", 15.0, theme.orange))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(1.0))
                        .child(
                            div()
                                .text_size(px(12.0 * scale))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child(format!("Conflict {} — pick a side", block + 1)),
                        )
                        .child(
                            div()
                                .text_size(px(11.0 * scale))
                                .text_color(theme.text_muted)
                                .child(format!("{hidden} lines hidden")),
                        ),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(3.0))
                        .p(px(2.0))
                        .rounded_full()
                        .border_1()
                        .border_color(theme.line_soft)
                        .bg(theme::tint(theme.surface_hover, 0.45))
                        .child(make_btn(
                            format!("conflict-gap-{block}-ours"),
                            snap.ours_label.clone(),
                            theme.blue,
                            Choice::Ours,
                        ))
                        .child(make_btn(
                            format!("conflict-gap-{block}-both"),
                            "Both".to_string(),
                            theme.text_secondary,
                            Choice::Both,
                        ))
                        .child(make_btn(
                            format!("conflict-gap-{block}-theirs"),
                            snap.theirs_label.clone(),
                            theme.pink,
                            Choice::Theirs,
                        )),
                ),
        )
        .into_any_element()
}

fn header_btn<F>(
    cx: &mut Context<ConflictView>,
    id: &str,
    icon_name: &'static str,
    danger: bool,
    theme: &Theme,
    on_click: F,
) -> Stateful<Div>
where
    F: Fn(&mut ConflictView, &ClickEvent, &mut Window, &mut Context<ConflictView>) + 'static,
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
        .child(icon(
            icon_name,
            15.0,
            if danger { theme.red } else { theme.text_muted },
        ))
}

fn detail_btn<F>(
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
        .h(px(24.0))
        .px(px(9.0))
        .rounded_full()
        .border_1()
        .border_color(theme.line)
        .bg(theme.surface_2)
        .flex()
        .items_center()
        .gap(px(4.0))
        .cursor_pointer()
        .text_size(px(11.0))
        .text_color(theme.text_secondary)
        .hover(move |style| {
            style
                .bg(theme.surface_hover)
                .border_color(theme.text_muted)
                .text_color(theme.text)
        })
        .on_click(cx.listener(on_click))
        .child(label.to_string())
}

fn take_all_btn<F>(
    cx: &mut Context<ConflictView>,
    id: &str,
    label: &str,
    color: gpui::Hsla,
    active: bool,
    scale: f32,
    on_click: F,
) -> Stateful<Div>
where
    F: Fn(&mut ConflictView, &ClickEvent, &mut Window, &mut Context<ConflictView>) + 'static,
{
    div()
        .id(SharedString::from(id.to_string()))
        .flex_1()
        .min_w(px(0.0))
        .h(px(24.0))
        .px(px(8.0))
        .rounded_full()
        .border_1()
        .border_color(theme::tint(color, 0.5))
        .when(active, |b| b.bg(theme::tint(color, 0.18)))
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .whitespace_nowrap()
        .cursor_pointer()
        .text_size(px(11.0 * scale))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(color)
        .hover(move |style| style.bg(theme::tint(color, 0.18)))
        .on_click(cx.listener(on_click))
        .child(label.to_string())
}

fn footer_btn(
    id: &str,
    icon_name: &'static str,
    label: &str,
    theme: &Theme,
    scale: f32,
    enabled: bool,
) -> Stateful<Div> {
    div()
        .id(SharedString::from(id.to_string()))
        .h(px(28.0))
        .px(px(13.0))
        .rounded_full()
        .border_1()
        .border_color(theme.line)
        .bg(theme.surface_2)
        .flex()
        .items_center()
        .gap(px(6.0))
        .text_size(px(12.0 * scale))
        .text_color(theme.text)
        .font_weight(gpui::FontWeight::MEDIUM)
        .when(enabled, |b| {
            b.cursor_pointer()
                .hover(move |style| style.bg(theme.surface_hover))
        })
        .when(!enabled, |b| b.opacity(0.45))
        .child(icon(icon_name, 12.0, if enabled { theme.text } else { theme.text_secondary }))
        .child(label.to_string())
}

fn save_btn(cx: &mut Context<ConflictView>, theme: &Theme, scale: f32, enabled: bool) -> Stateful<Div> {
    let fg = theme::hsla(crate::theme::tokens::scale::ON_ACCENT);
    let bg = theme::mix(theme::hsla(0x000000ff), theme.teal, 0.82);
    div()
        .id("conflict-save")
        .h(px(28.0))
        .px(px(13.0))
        .rounded_full()
        .bg(bg)
        .flex()
        .items_center()
        .gap(px(6.0))
        .cursor_pointer()
        .text_size(px(12.0 * scale))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(fg)
        .when(enabled, |b| {
            b.hover(move |style| style.bg(theme.teal))
                .on_click(cx.listener(move |view, _ev, _w, cx| view.save(cx)))
        })
        .when(!enabled, |b| b.opacity(0.45))
        .child(icon("lucide/save", 12.0, fg))
        .child("Save & resolve".to_string())
}
