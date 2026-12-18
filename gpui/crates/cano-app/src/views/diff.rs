//! Diff overlay (`DiffView.vue`): a floating card over the tab bar/sidebar/graph (the Changes pane
//! stays visible). Three modes share the split plan (`diffplan.rs`): Inline walks the source lines,
//! Split pairs del/add per plan row, Compare lists each side's own lines off the same shared scroll
//! with a ribbon gutter (no fractional interpolation, no wrap — see gpui-progress.md deviations).
//! Syntax highlighting is not ported yet: rows render plain mono text with word-level change marks
//! (common prefix/suffix) and find highlights.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::*;
use gpui::{
    AnyElement, ClickEvent, Context, Div, Entity, Focusable, Hsla, IntoElement, KeyDownEvent, Render, ScrollStrategy,
    SharedString, Stateful, StyledText, TextRun, UniformListScrollHandle, Window, div, px, uniform_list,
};

use cano_core::git::diff::{DiffLine, DiffMeta};

use crate::runtime;
use crate::state::feedback::Feedback;
use crate::state::repo::RepoStore;
use crate::state::ui::UiSettings;
use crate::theme::{self, Theme};
use crate::ui::icon::icon;
use crate::ui::text_input::TextInput;
use crate::views::diffplan::{self, ComparePlan, Segment, SplitPlan};
use crate::views::highlight;
use crate::views::preview::{FilePreview, PreviewRequest};

pub const ROW_H: f32 = 20.0;
const GUTTER_W: f32 = 58.0;
/// Inline mode shows both line numbers (old | new), like the Vue inline view.
const INLINE_GUTTER_W: f32 = 84.0;

#[derive(Debug, Clone, PartialEq)]
pub enum DiffSource {
    /// `staged` = HEAD→Index view; otherwise Index→Working tree.
    Workdir { staged: bool },
    Commit { hash: String },
    Stash { hash: String },
}

impl DiffSource {
    pub fn source_chip(&self) -> String {
        let short = |hash: &str| hash.chars().take(7).collect::<String>();
        match self {
            DiffSource::Workdir { staged: true } => "staged".to_string(),
            DiffSource::Workdir { staged: false } => "working directory".to_string(),
            DiffSource::Commit { hash } => format!("{} · commit", short(hash)),
            DiffSource::Stash { hash } => format!("{} · stash", short(hash)),
        }
    }
    /// (old label, new label) for the split/compare pane heads.
    pub fn pane_labels(&self) -> (String, String) {
        match self {
            DiffSource::Workdir { staged: true } => ("HEAD".to_string(), "Index".to_string()),
            DiffSource::Workdir { staged: false } => ("Index".to_string(), "Working tree".to_string()),
            DiffSource::Commit { hash } => {
                let short: String = hash.chars().take(7).collect();
                (format!("{short}^"), short)
            }
            DiffSource::Stash { hash } => {
                let short: String = hash.chars().take(7).collect();
                (format!("{short}^"), format!("stash {short}"))
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DiffRequest {
    pub repo: String,
    pub file: String,
    pub source: DiffSource,
}

pub struct DiffDeps {
    pub repos: Entity<RepoStore>,
    pub ui: Entity<UiSettings>,
    pub feedback: Entity<Feedback>,
    pub preview: Entity<FilePreview>,
}

/// One materialized visual row for the uniform list (wrap expands source lines into sub-rows).
#[derive(Debug, Clone)]
enum VRow {
    /// Inline source line (kind del/add/ctx/meta), `sub` = wrap continuation index.
    Inline { src: usize, sub: usize },
    /// Split plan row, `sub` = wrap continuation index (max over both sides).
    Split { row: usize, sub: usize },
    /// Compare row: plan row index off the shared scroll (no wrap in v1).
    Compare { row: usize },
    /// "⋯ N unchanged lines" band between hunks (headers off).
    Gap { hidden: usize },
}

pub struct DiffView {
    repos: Entity<RepoStore>,
    ui: Entity<UiSettings>,
    feedback: Entity<Feedback>,
    preview: Entity<FilePreview>,
    request: Option<DiffRequest>,
    lines: Arc<[DiffLine]>,
    meta: DiffMeta,
    loading: bool,
    load_seq: u64,
    full_file: bool,
    full_lines: Option<Arc<[DiffLine]>>,
    fullscreen: bool,
    scroll: UniformListScrollHandle,
    find_open: bool,
    find_input: Entity<TextInput>,
    find_matches: Vec<usize>,
    match_pos: usize,
    change_pos: usize,
    full_width_side: Option<bool>, // Some(true) = right pane only
    vscode_available: bool,
    worktree_exists: bool,
    wrap_cache: HashMap<(usize, usize), Vec<String>>,
    /// Tokenizer contexts + word marks of the lines on screen, rebuilt only when those lines change.
    analysis: Option<DiffAnalysis>,
    /// Set by toolbar counter/find handlers; consumed by render_body which owns the row mapping.
    pending_change_scroll: bool,
    pending_match_scroll: bool,
}

impl DiffView {
    pub fn new(cx: &mut Context<Self>, deps: DiffDeps) -> DiffView {
        let find_input = cx.new(|cx| TextInput::new(cx, "Find in diff…", String::new(), false));
        // Typing in the find box recomputes matches (the Vue `@input` handler).
        cx.observe(&find_input, |view, _, cx| {
            view.recompute_find(cx);
            cx.notify();
        })
        .detach();
        DiffView {
            repos: deps.repos,
            ui: deps.ui,
            feedback: deps.feedback,
            preview: deps.preview,
            request: None,
            lines: Arc::from([]),
            meta: DiffMeta { binary: false, image: false },
            loading: false,
            load_seq: 0,
            full_file: false,
            full_lines: None,
            fullscreen: false,
            scroll: UniformListScrollHandle::default(),
            find_open: false,
            find_input,
            find_matches: Vec::new(),
            match_pos: 0,
            change_pos: 0,
            full_width_side: None,
            vscode_available: false,
            worktree_exists: false,
            wrap_cache: HashMap::new(),
            analysis: None,
            pending_change_scroll: false,
            pending_match_scroll: false,
        }
    }

    pub fn is_open(&self) -> bool {
        self.request.is_some()
    }

    /// The file and source on screen, for the file list's selected row.
    pub fn shown(&self) -> Option<(String, DiffSource)> {
        self.request.as_ref().map(|r| (r.file.clone(), r.source.clone()))
    }

    pub fn toggle_fullscreen(&mut self, cx: &mut Context<Self>) {
        self.fullscreen = !self.fullscreen;
        cx.notify();
    }

    pub fn open(&mut self, cx: &mut Context<Self>, request: DiffRequest) {
        self.request = Some(request);
        self.full_file = false;
        self.full_lines = None;
        self.full_width_side = None;
        self.change_pos = 0;
        self.find_open = false;
        self.find_matches.clear();
        self.match_pos = 0;
        self.wrap_cache.clear();
        self.scroll = UniformListScrollHandle::default();
        self.load(cx);
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.request = None;
        cx.notify();
    }

    /// Opens the find bar and focuses it — driven by RootView's SearchCommits action,
    /// because the card's own keydown handler only runs while focus is inside the card.
    pub fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_open() {
            return;
        }
        self.find_open = true;
        let handle = self.find_input.focus_handle(cx);
        window.focus(&handle, cx);
        cx.notify();
    }

    /// Escape routing owned by RootView: closes the find bar first, then the diff.
    pub fn handle_escape(&mut self, cx: &mut Context<Self>) -> bool {
        if self.find_open {
            self.find_open = false;
            cx.notify();
            return true;
        }
        if self.is_open() {
            self.close(cx);
            return true;
        }
        false
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let Some(req) = self.request.clone() else { return };
        self.load_seq += 1;
        let seq = self.load_seq;
        self.loading = true;
        self.lines = Arc::from([]);
        let ignore_ws = self.ui.read(cx).diff_ignore_whitespace;
        let task_repo = req.repo.clone();
        let task_file = req.file.clone();
        let source = req.source.clone();
        let rx = runtime::core_task(async move {
            let (lines, meta) = match &source {
                DiffSource::Workdir { staged } => {
                    let lines = cano_core::git::changes::diff(&task_repo, &task_file, *staged, None, ignore_ws).await;
                    let meta = cano_core::git::changes::diff_meta(&task_repo, &task_file, *staged).await;
                    (lines, meta)
                }
                DiffSource::Commit { hash } => {
                    let got = cano_core::git::commits::commit_file_diff_with_meta(
                        &task_repo,
                        hash,
                        &task_file,
                        None,
                        ignore_ws,
                    )
                    .await;
                    (got.lines, got.meta)
                }
                DiffSource::Stash { hash } => {
                    let lines =
                        cano_core::git::files::stash_file_diff(&task_repo, hash, &task_file, None, ignore_ws).await;
                    let binary = lines.iter().any(|l| l.kind == "meta" && l.text.contains("Binary files"));
                    let image = is_image_path(&task_file);
                    (lines, DiffMeta { binary, image })
                }
            };
            // VS Code availability is not part of OpenInTargets; the button always shows and
            // surfaces the spawn error when `code` is missing.
            Ok::<_, String>((lines, meta, true))
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                if view.load_seq != seq {
                    return;
                }
                view.loading = false;
                if let Ok(Ok((lines, meta, vscode))) = result {
                    view.lines = Arc::from(lines);
                    view.meta = meta;
                    view.vscode_available = vscode;
                    view.worktree_exists =
                        std::path::Path::new(&req.repo).join(&req.file).exists();
                    view.wrap_cache.clear();
                    view.recompute_find(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn load_full_file(&mut self, cx: &mut Context<Self>) {
        let Some(req) = self.request.clone() else { return };
        let task_repo = req.repo.clone();
        let task_file = req.file.clone();
        let source = req.source.clone();
        let rx = runtime::core_task(async move {
            let content = match &source {
                DiffSource::Workdir { staged } => {
                    cano_core::git::changes::file_content(&task_repo, &task_file, *staged).await
                }
                DiffSource::Commit { hash } => {
                    cano_core::git::commits::commit_file_content(&task_repo, hash, &task_file).await
                }
                DiffSource::Stash { hash } => {
                    cano_core::git::files::stash_file_content(&task_repo, hash, &task_file).await
                }
            };
            Ok::<_, String>(content.content.unwrap_or_default())
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(text)) = rx.await {
                let _ = this.update(cx, |view, cx| {
                    let lines = cano_core::git::diff::text_to_diff_lines(&req.file, &text, cano_core::git::diff::WholeFile::Ctx);
                    view.full_lines = Some(Arc::from(lines));
                    view.wrap_cache.clear();
                    view.recompute_find(cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn active_lines(&self) -> &Arc<[DiffLine]> {
        if self.full_file {
            if let Some(full) = &self.full_lines {
                return full;
            }
        }
        &self.lines
    }

    fn recompute_find(&mut self, cx: &mut Context<Self>) {
        let query = self.find_input.read(cx).value().trim().to_lowercase();
        self.find_matches.clear();
        self.match_pos = 0;
        if query.is_empty() {
            return;
        }
        let lines = self.active_lines().clone();
        for (i, line) in lines.iter().enumerate() {
            if line.text.to_lowercase().contains(&query) {
                self.find_matches.push(i);
            }
        }
    }

    fn refresh_status(&self, cx: &mut Context<Self>, dir: String) {
        let task_dir = dir.clone();
        let rx = runtime::core_task(async move { cano_core::git::status::status_for(&task_dir).await });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(status)) = rx.await {
                let _ = this.update(cx, |view, cx| {
                    view.repos.update(cx, |repos, _| repos.apply_status(status));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Stage/unstage one hunk (1-based ordinal in the raw patch) for workdir sources.
    fn stage_hunk(&mut self, cx: &mut Context<Self>, ordinal: usize) {
        let Some(req) = self.request.clone() else { return };
        let DiffSource::Workdir { staged } = req.source else { return };
        let repo = req.repo.clone();
        let file = req.file.clone();
        let task_repo = repo.clone();
        let rx = runtime::core_task(async move {
            // `ordinal` is 1-based in the view; core `stage_hunks` indexes hunks from 0.
            cano_core::git::files::stage_hunks(&task_repo, &file, staged, &[(ordinal - 1) as i64], staged).await
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                match &result {
                    Ok(Ok(())) => {
                        view.refresh_status(cx, repo);
                        view.load(cx);
                    }
                    Ok(Err(e)) => {
                        view.feedback.update(cx, |feedback, _| feedback.notify_error(e.clone()));
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn stats(&self) -> (usize, usize) {
        let mut adds = 0usize;
        let mut dels = 0usize;
        for line in self.active_lines().iter() {
            match line.kind {
                "add" => adds += 1,
                "del" => dels += 1,
                _ => {}
            }
        }
        (adds, dels)
    }

    fn copy_all(&self, cx: &mut Context<Self>, right_side: bool) {
        let Some(req) = self.request.clone() else { return };
        let repo = req.repo.clone();
        let file = req.file.clone();
        let source = req.source.clone();
        let rx = runtime::core_task(async move {
            let content = match (&source, right_side) {
                (DiffSource::Workdir { staged: true }, false) => {
                    cano_core::git::commits::commit_file_content(&repo, "HEAD", &file).await
                }
                (DiffSource::Workdir { staged: true }, true) => {
                    cano_core::git::changes::file_content(&repo, &file, true).await
                }
                (DiffSource::Workdir { staged: false }, false) => {
                    cano_core::git::changes::file_content(&repo, &file, true).await
                }
                (DiffSource::Workdir { staged: false }, true) => {
                    cano_core::git::changes::file_content(&repo, &file, false).await
                }
                (DiffSource::Commit { hash }, false) => {
                    cano_core::git::commits::commit_file_content(&repo, &format!("{hash}^"), &file).await
                }
                (DiffSource::Commit { hash }, true) => {
                    cano_core::git::commits::commit_file_content(&repo, hash, &file).await
                }
                (DiffSource::Stash { hash }, false) => {
                    cano_core::git::commits::commit_file_content(&repo, &format!("{hash}^"), &file).await
                }
                (DiffSource::Stash { hash }, true) => {
                    cano_core::git::files::stash_file_content(&repo, hash, &file).await
                }
            };
            Ok::<_, String>(content)
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                if let Ok(Ok(content)) = result {
                    match content.content {
                        Some(text) => cx.write_to_clipboard(gpui::ClipboardItem::new_string(text)),
                        None => {
                            view.feedback.update(cx, |feedback, _| {
                                feedback.notify_error("That side has no text content to copy");
                            });
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

pub fn is_image_path(path: &str) -> bool {
    let lower = path.to_lowercase();
    [".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp", ".svg", ".ico"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

pub fn is_previewable_path(path: &str) -> bool {
    let lower = path.to_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown") || lower.ends_with(".mdown") || lower.ends_with(".json")
}

/// HTML/PDF open in the OS browser instead of the preview modal (`utils/preview.ts`).
pub fn is_browser_path(path: &str) -> bool {
    let lower = path.to_lowercase();
    lower.ends_with(".html") || lower.ends_with(".htm") || lower.ends_with(".pdf")
}


/// Parse `@@ -a(,b)? +c(,d)? @@` → (old_start, new_start).
fn parse_hunk_starts(text: &str) -> Option<(usize, usize)> {
    let mut old_start = None;
    let mut new_start = None;
    for part in text.split_whitespace() {
        if let Some(rest) = part.strip_prefix('-') {
            old_start = rest.split(',').next().and_then(|n| n.parse().ok());
        } else if let Some(rest) = part.strip_prefix('+') {
            new_start = rest.split(',').next().and_then(|n| n.parse().ok());
        }
    }
    match (old_start, new_start) {
        (Some(o), Some(n)) => Some((o, n)),
        _ => None,
    }
}

fn is_diff_header_meta(line: &DiffLine) -> bool {
    line.kind == "meta"
        && (line.text.starts_with("diff --git")
            || line.text.starts_with("index ")
            || line.text.starts_with("--- ")
            || line.text.starts_with("+++ "))
}

/// The line body without its diff sigil (+/-/space), as rendered.
pub fn body_of(text: &str) -> &str {
    match text.as_bytes().first() {
        Some(b'+') | Some(b'-') | Some(b' ') => &text[1..],
        _ => text,
    }
}

/// Expand tabs for mono display (4-space stops are approximated with a fixed 4 spaces per tab).
fn display_text(text: &str) -> String {
    if text.contains('\t') {
        text.replace('\t', "    ")
    } else {
        text.to_string()
    }
}

impl Render for DiffView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::active(cx);
        let ui_snap = self.ui.read(cx).clone();
        let scale = (ui_snap.font_size as f32 / 14.0) * (ui_snap.zoom as f32 / 100.0);
        let Some(req) = self.request.clone() else {
            return div().into_any_element();
        };
        let window_width = window.bounds().size.width.to_i32() as f32;
        let right_offset = crate::views::panel_layout::right_panel_width(window, &ui_snap) + 12.0;
        let fullscreen = self.fullscreen;
        let card_wrap = |card: Div| -> gpui::Stateful<Div> {
            let mut wrap = div()
                .id("diff-overlay")
                .absolute()
                .occlude()
                .child(card);
            wrap = if fullscreen {
                wrap.left(px(0.0)).right(px(0.0)).top(px(0.0)).bottom(px(0.0))
            } else {
                wrap.left(px(6.0))
                    .right(px(right_offset))
                    .top(px(6.0))
                    .bottom(px(6.0))
            };
            wrap
        };
        let card = div()
            .size_full()
            .flex()
            .flex_col()
            .rounded(px(if fullscreen { 0.0 } else { 12.0 }))
            .border_1()
            .border_color(theme.line_soft)
            .bg(theme.surface_1)
            .font(theme.ui_font())
            .text_size(px(13.0 * scale))
            .text_color(theme.text)
            .on_key_down(cx.listener(|view, ev: &KeyDownEvent, _w, cx| {
                let key = ev.keystroke.key.as_str();
                let mods = ev.keystroke.modifiers;
                if (mods.control || mods.platform) && key == "f" {
                    cx.stop_propagation();
                    view.find_open = true;
                    let handle = view.find_input.focus_handle(cx);
                    _w.focus(&handle, cx);
                    cx.notify();
                } else if key == "escape" {
                    cx.stop_propagation();
                    if view.find_open {
                        view.find_open = false;
                    } else {
                        view.close(cx);
                        return;
                    }
                    cx.notify();
                }
            }))
            .overflow_hidden()
            .child(self.render_header(cx, window, &theme, &ui_snap, scale, &req))
            .child(self.render_toolbar(cx, window, &theme, &ui_snap, scale))
            .child(self.render_body(cx, window, &theme, &ui_snap, scale, window_width));
        card_wrap(card).into_any_element()
    }
}

pub(crate) fn os_open(path: &std::path::Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        // explorer.exe takes the path as one argument; `cmd /c start` would run anything after a `&` in a file name.
        std::process::Command::new("explorer.exe")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = path;
        Err("no system opener on this platform".to_string())
    }
}

/// `.segmented` pill used by the diff header/toolbar: faint fill, hairline border, 3px gaps.
fn diff_seg_pill(theme: &Theme) -> Div {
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
}

/// 24x24 circular icon button inside a diff segmented pill.
fn diff_icon_btn(
    cx: &mut Context<DiffView>,
    id: &str,
    icon_name: &'static str,
    active: bool,
    danger: bool,
    theme: &Theme,
    on_click: impl Fn(&mut DiffView, &ClickEvent, &mut Window, &mut Context<DiffView>) + 'static,
) -> Stateful<Div> {
    let fg = if danger {
        theme.red
    } else if active {
        theme.green
    } else {
        theme.text_muted
    };
    div()
        .id(SharedString::from(id.to_string()))
        .size(px(24.0))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(active, |b| b.bg(theme::tint(theme.green, 0.14)))
        .when(danger, |b| b.bg(theme::tint(theme.red, 0.08)))
        .hover(move |style| {
            if danger {
                style.bg(theme::tint(theme.red, 0.18))
            } else if active {
                style.bg(theme::tint(theme.green, 0.14))
            } else {
                style.bg(theme.surface_hover)
            }
        })
        .on_click(cx.listener(on_click))
        .child(icon(icon_name, 15.0, fg))
}

/// 24x24 pane-head action button (copy all / full width).
fn pane_icon_btn(
    cx: &mut Context<DiffView>,
    id: String,
    icon_name: &'static str,
    active: bool,
    theme: &Theme,
    on_click: impl Fn(&mut DiffView, &ClickEvent, &mut Window, &mut Context<DiffView>) + 'static,
) -> Stateful<Div> {
    let fg = if active { theme.teal } else { theme.text_muted };
    div()
        .id(SharedString::from(id))
        .size(px(24.0))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(active, |b| b.bg(theme::tint(theme.teal, 0.12)))
        .hover(move |style| {
            if active {
                style.bg(theme::tint(theme.teal, 0.12))
            } else {
                style.bg(theme.surface_hover)
            }
        })
        .on_click(cx.listener(on_click))
        .child(icon(icon_name, 14.0, fg))
}

/// 24x24 arrow button for the find/change navigation pills.
fn diff_nav_btn(
    cx: &mut Context<DiffView>,
    id: &str,
    icon_name: &'static str,
    enabled: bool,
    theme: &Theme,
    on_click: impl Fn(&mut DiffView, &ClickEvent, &mut Window, &mut Context<DiffView>) + 'static,
) -> Stateful<Div> {
    div()
        .id(SharedString::from(id.to_string()))
        .size(px(24.0))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(!enabled, |b| b.opacity(0.45))
        .when(enabled, |b| b.hover(move |style| style.bg(theme.surface_hover)))
        .on_click(cx.listener(on_click))
        .child(icon(icon_name, 15.0, theme.text_muted))
}

/// Per-load analysis of a diff: one sequential tokenizer pass and the word-level marks.
struct DiffAnalysis {
    lines: Arc<[DiffLine]>,
    file: String,
    contexts: Rc<Vec<(highlight::Section, highlight::TokState)>>,
    lang: Rc<highlight::Lang>,
    marks: Rc<HashMap<usize, Vec<(usize, usize)>>>,
    gaps: Rc<HashMap<usize, usize>>,
}

/// Snapshot handed to the uniform_list row closure (rows are materialized visual rows).
struct DiffSnap {
    source: Arc<[DiffLine]>,
    theme: Theme,
    scale: f32,
    rows: Rc<Vec<VRow>>,
    plan: Option<Rc<SplitPlan>>,
    compare: Option<Rc<ComparePlan>>,
    mode: String,
    contexts: Rc<Vec<(highlight::Section, highlight::TokState)>>,
    lang: Rc<highlight::Lang>,
    /// Hidden-line counts before each hunk (source index of the hunk line).
    gaps: Rc<HashMap<usize, usize>>,
    marks: Rc<HashMap<usize, Vec<(usize, usize)>>>,
    find: Rc<HashMap<usize, Vec<(usize, usize)>>>,
    find_current: Option<usize>,
    wrapped: Rc<HashMap<usize, Vec<String>>>,
    full_width: Option<bool>,
    /// Hunk headers hidden (the default): compare mode draws a dashed rule at hunk boundaries instead.
    headers_off: bool,
    /// (staged_view, unstage_label) for hunk staging buttons in inline mode.
    hunk_stage: Option<(bool, bool)>,
    /// Per source line: 1-based hunk ordinal the line belongs to (for stage buttons).
    hunk_ordinals: Rc<Vec<usize>>,
    entity: Entity<DiffView>,
}

impl DiffView {
    fn render_header(
        &self,
        cx: &mut Context<Self>,
        _window: &mut Window,
        theme: &Theme,
        _ui: &UiSettings,
        scale: f32,
        req: &DiffRequest,
    ) -> Div {
        let (folder, name) = match req.file.rsplit_once('/') {
            Some((dir, file)) => (format!("{dir}/"), file.to_string()),
            None => (String::new(), req.file.clone()),
        };
        let show_stats = !self.loading && !self.meta.binary && !self.meta.image && !self.full_file;
        let (adds, dels) = self.stats();
        let mut row = div()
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
                    .items_center()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .when(!folder.is_empty(), |p| {
                        p.child(
                            div()
                                .text_size(px(13.0 * scale))
                                .text_color(theme.text_muted)
                                .child(folder),
                        )
                    })
                    .child(
                        div()
                            .text_size(px(13.0 * scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(name),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .h(px(20.0))
                    .px(px(8.0))
                    .rounded_full()
                    .bg(theme::tint(theme.teal, 0.14))
                    .flex()
                    .items_center()
                    .text_size(px(11.0 * scale))
                    .text_color(theme.teal)
                    .child(req.source.source_chip()),
            );
        if show_stats {
            row = row.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .flex_none()
                    .font(theme.mono_font())
                    .text_size(px(11.0 * scale))
                    .child(div().text_color(theme.green).child(format!("+{adds}")))
                    .child(div().text_color(theme.red).child(format!("-{dels}"))),
            );
        }
        if self.full_file {
            row = row.child(
                div()
                    .flex_none()
                    .px(px(7.0))
                    .py(px(2.0))
                    .rounded(px(10.0))
                    .border_1()
                    .border_color(theme.line)
                    .text_size(px(10.0 * scale))
                    .text_color(theme.text_muted)
                    .child("full file".to_string()),
            );
        }
        if self.loading {
            row = row.child(
                div()
                    .flex_none()
                    .text_size(px(11.0 * scale))
                    .text_color(theme.text_muted)
                    .child("loading…".to_string()),
            );
        }
        row = row.child(div().flex_1());

        // `.diff-header-center`: editor pill, preview button, fullscreen+close pill.
        if self.worktree_exists || self.vscode_available {
            let mut editors = diff_seg_pill(theme);
            if self.worktree_exists {
                editors = editors.child(diff_icon_btn(
                    cx,
                    "diff-editor",
                    "lucide/file-text",
                    false,
                    false,
                    theme,
                    {
                        let repo = req.repo.clone();
                        let file = req.file.clone();
                        move |view, _ev, _w, cx| {
                            let result = cano_core::open_in::open_file_in_editor("default", &repo, &file, os_open);
                            if let Err(e) = result {
                                view.feedback.update(cx, |feedback, _| feedback.notify_error(e));
                            }
                        }
                    },
                ));
            }
            if self.vscode_available {
                editors = editors.child(diff_icon_btn(
                    cx,
                    "diff-vscode",
                    "devicon/vscode",
                    false,
                    false,
                    theme,
                    {
                        let repo = req.repo.clone();
                        let file = req.file.clone();
                        move |view, _ev, _w, cx| {
                            let target = std::path::Path::new(&repo).join(&file);
                            if let Err(e) = cano_core::open_in::open_vscode(&target.to_string_lossy(), &repo) {
                                view.feedback.update(cx, |feedback, _| feedback.notify_error(e));
                            }
                        }
                    },
                ));
            }
            row = row.child(editors);
        }
        if is_previewable_path(&req.file) {
            row = row.child(
                div()
                    .id("diff-preview")
                    .h(px(24.0))
                    .px(px(9.0))
                    .rounded_full()
                    .border_1()
                    .border_color(theme.line)
                    .bg(theme.surface_2)
                    .flex()
                    .items_center()
                    .gap(px(7.0))
                    .cursor_pointer()
                    .hover(move |style| {
                        style
                            .bg(theme.surface_3)
                            .border_color(theme.text_muted)
                            .text_color(theme.text)
                    })
                    .text_size(px(12.0 * scale))
                    .text_color(theme.text_secondary)
                    .on_click(cx.listener(|view, _ev, _w, cx| {
                        let Some(request) = view.request.clone() else { return };
                        let preview_request = PreviewRequest {
                            repo: request.repo.clone(),
                            file: request.file.clone(),
                            source: request.source.clone(),
                        };
                        view.preview.update(cx, |preview, cx| preview.open(cx, preview_request));
                    }))
                    .child(icon("lucide/eye", 13.0, theme.text_muted))
                    .child("Preview".to_string()),
            );
        }
        let mut actions = diff_seg_pill(theme);
        actions = actions.child(diff_icon_btn(
            cx,
            "diff-fullscreen",
            if self.fullscreen { "lucide/minimize" } else { "lucide/maximize" },
            false,
            false,
            theme,
            |view, _ev, _w, cx| view.toggle_fullscreen(cx),
        ));
        actions = actions.child(diff_icon_btn(
            cx,
            "diff-close",
            "lucide/x",
            false,
            true,
            theme,
            |view, _ev, _w, cx| view.close(cx),
        ));
        row.child(actions)
    }

    fn render_toolbar(&mut self, cx: &mut Context<Self>, window: &mut Window, theme: &Theme, ui: &UiSettings, scale: f32) -> Div {
        let mode = ui.diff_view_mode.clone();
        let mut view_pill = diff_seg_pill(theme);
        for (value, label, icon_name) in [
            ("inline", "Inline", "lucide/rows3"),
            ("split", "Split", "lucide/columns2"),
            ("compare", "Compare", "lucide/git-compare-arrows"),
        ] {
            let active = mode == value;
            let value_owned = value.to_string();
            let fg = if active { theme.green } else { theme.text_muted };
            view_pill = view_pill.child(
                div()
                    .id(SharedString::from(format!("diff-mode-{value}")))
                    .h(px(24.0))
                    .px(px(10.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .when(active, |btn| {
                        btn.bg(theme::tint(theme.green, 0.14))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                    })
                    .when(!active, |btn| btn.hover(move |style| style.text_color(theme.text)))
                    .on_click(cx.listener({
                        let value_owned = value_owned.clone();
                        move |view, _ev, _w, cx| {
                            view.ui.update(cx, |ui, _| {
                                ui.diff_view_mode = value_owned.clone();
                                ui.save();
                            });
                            cx.notify();
                        }
                    }))
                    .text_size(px(12.0 * scale))
                    .text_color(if active { theme.green } else { theme.text_muted })
                    .child(icon(icon_name, 14.0, fg))
                    .child(label.to_string()),
            );
        }

        // Display options: headers, wrap, whitespace, blame lens, full file.
        let ui_snap = self.ui.read(cx).clone();
        let mut opts_pill = diff_seg_pill(theme);
        opts_pill = opts_pill.child(diff_icon_btn(
            cx,
            "diff-tgl-headers",
            "lucide/heading",
            ui_snap.diff_show_headers,
            false,
            theme,
            |view, _ev, _w, cx| {
                view.ui.update(cx, |ui, _| {
                    ui.diff_show_headers = !ui.diff_show_headers;
                    ui.save();
                });
                cx.notify();
            },
        ));
        opts_pill = opts_pill.child(diff_icon_btn(
            cx,
            "diff-tgl-wrap",
            "lucide/wrap-text",
            ui_snap.diff_wrap,
            false,
            theme,
            |view, _ev, _w, cx| {
                view.ui.update(cx, |ui, _| {
                    ui.diff_wrap = !ui.diff_wrap;
                    ui.save();
                });
                cx.notify();
            },
        ));
        opts_pill = opts_pill.child(diff_icon_btn(
            cx,
            "diff-tgl-ws",
            "lucide/space",
            ui_snap.diff_ignore_whitespace,
            false,
            theme,
            |view, _ev, _w, cx| {
                view.ui.update(cx, |ui, _| {
                    ui.diff_ignore_whitespace = !ui.diff_ignore_whitespace;
                    ui.save();
                });
                cx.notify();
            },
        ));
        opts_pill = opts_pill.child(diff_icon_btn(
            cx,
            "diff-tgl-blame-lens",
            "lucide/history",
            ui_snap.blame_lens,
            false,
            theme,
            |view, _ev, _w, cx| {
                view.ui.update(cx, |ui, _| {
                    ui.blame_lens = !ui.blame_lens;
                    ui.save();
                });
                cx.notify();
            },
        ));
        opts_pill = opts_pill.child(diff_icon_btn(
            cx,
            "diff-tgl-full",
            "lucide/unfold-vertical",
            self.full_file,
            false,
            theme,
            |view, _ev, _w, cx| {
                view.full_file = !view.full_file;
                if view.full_file && view.full_lines.is_none() {
                    view.load_full_file(cx);
                }
                view.wrap_cache.clear();
                view.scroll = UniformListScrollHandle::default();
                view.recompute_find(cx);
                cx.notify();
            },
        ));

        // Change counter (cycles through change regions; targets are computed in the body build).
        let plan = diffplan::build_split_plan(self.active_lines());
        let total_changes = plan.change_rows.len();
        let change_pos = self.change_pos;
        let change_idx = if total_changes == 0 { 0 } else { (change_pos % total_changes) + 1 };
        let change_label = format!("{change_idx}/{total_changes}");
        let change_nav = diff_seg_pill(theme)
            .child(diff_nav_btn(cx, "diff-change-up", "lucide/arrow-up", total_changes > 0, theme, move |view, _ev, _w, cx| {
                if total_changes > 0 {
                    view.change_pos = (change_pos + total_changes - 1) % total_changes;
                    view.pending_change_scroll = true;
                    cx.notify();
                }
            }))
            .child(
                div()
                    .min_w(px(34.0))
                    .px(px(6.0))
                    .py(px(2.0))
                    .text_center()
                    .text_size(px(11.0 * scale))
                    .text_color(theme.text_muted)
                    .when(total_changes == 0, |c| c.opacity(0.45))
                    .child(change_label),
            )
            .child(diff_nav_btn(cx, "diff-change-down", "lucide/arrow-down", total_changes > 0, theme, move |view, _ev, _w, cx| {
                if total_changes > 0 {
                    view.change_pos = (change_pos + 1) % total_changes;
                    view.pending_change_scroll = true;
                    cx.notify();
                }
            }))
            .child(
                div()
                    .pr(px(8.0))
                    .pl(px(2.0))
                    .text_size(px(11.0 * scale))
                    .text_color(theme.text_muted)
                    .child("changes".to_string()),
            );

        // Find pill: search field + nav arrows + match counter.
        let query = self.find_input.read(cx).value().to_string();
        let matches = self.find_matches.len();
        let match_label = if matches == 0 {
            "0/0".to_string()
        } else {
            format!("{}/{}", (self.match_pos % matches) + 1, matches)
        };
        let mut search_field = div()
            .on_key_down(cx.listener(|view, ev: &KeyDownEvent, _w, cx| {
                if ev.keystroke.key == "enter" {
                    let backwards = ev.keystroke.modifiers.shift;
                    view.next_match(cx, backwards);
                }
            }))
            .flex()
            .items_center()
            .gap(px(6.0))
            .pl(px(8.0))
            .pr(px(8.0))
            .child(icon("lucide/search", 15.0, theme.text_muted))
            .child(
                div()
                    .w(px(130.0))
                    .h(px(24.0))
                    .flex()
                    .items_center()
                    .text_size(px(11.0 * scale))
                    .text_color(theme.text)
                    .child(self.find_input.clone()),
            );
        if !query.is_empty() {
            search_field = search_field.child(
                div()
                    .id("diff-find-clear")
                    .cursor_pointer()
                    .text_size(px(14.0 * scale))
                    .text_color(theme.text_muted)
                    .hover(move |style| style.text_color(theme.text))
                    .on_click(cx.listener(|view, _ev, _w, cx| {
                        view.find_input.update(cx, |i, cx| i.set_value_programmatic(String::new(), cx));
                        cx.notify();
                    }))
                    .child("x".to_string()),
            );
        }
        search_field = search_field
            .child(diff_nav_btn(cx, "diff-find-up", "lucide/arrow-up", matches > 0, theme, |view, _ev, _w, cx| {
                view.next_match(cx, true);
            }))
            .child(
                div()
                    .min_w(px(34.0))
                    .px(px(6.0))
                    .py(px(2.0))
                    .text_center()
                    .text_size(px(11.0 * scale))
                    .text_color(theme.text_muted)
                    .when(matches == 0, |c| c.opacity(0.45))
                    .child(match_label),
            )
            .child(diff_nav_btn(cx, "diff-find-down", "lucide/arrow-down", matches > 0, theme, |view, _ev, _w, cx| {
                view.next_match(cx, false);
            }));
        let search_pill = diff_seg_pill(theme).child(search_field);

        let win_w = window.bounds().size.width.as_f32();
        let available = if self.fullscreen {
            win_w
        } else {
            win_w - 6.0 - (crate::views::panel_layout::right_panel_width(window, ui) + 12.0)
        };
        let bar = div()
            .flex_none()
            .bg(theme.surface_0)
            .border_b_1()
            .border_color(theme.line_soft);
        // Electron wraps the toolbar onto two rows when the diff overlay is narrow.
        if available < 900.0 {
            bar.flex()
                .flex_col()
                .gap(px(2.0))
                .px(px(12.0))
                .py(px(5.0))
                .child(div().flex().items_center().gap(px(8.0)).h(px(30.0)).child(view_pill).child(opts_pill))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(px(8.0))
                        .h(px(30.0))
                        .child(search_pill)
                        .child(change_nav),
                )
        } else {
            bar.h(px(38.0))
                .px(px(12.0))
                .py(px(5.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(view_pill)
                .child(opts_pill)
                .child(div().flex_1())
                .child(search_pill)
                .child(change_nav)
        }
    }

    fn next_match(&mut self, cx: &mut Context<Self>, backwards: bool) {
        if self.find_matches.is_empty() {
            return;
        }
        let n = self.find_matches.len();
        self.match_pos = if backwards {
            (self.match_pos + n - 1) % n
        } else {
            (self.match_pos + 1) % n
        };
        self.pending_match_scroll = true;
        cx.notify();
    }

    fn render_body(
        &mut self,
        cx: &mut Context<Self>,
        window: &mut Window,
        theme: &Theme,
        ui: &UiSettings,
        scale: f32,
        window_width: f32,
    ) -> AnyElement {
        if self.loading {
            return div()
                .flex_1()
                .min_h_0()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.0 * scale))
                .text_color(theme.text_muted)
                .child("Loading diff…".to_string())
                .into_any_element();
        }
        if self.meta.image && !self.full_file {
            return div()
                .flex_1()
                .min_h_0()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.0 * scale))
                .text_color(theme.text_muted)
                .child("Image diffs are not rendered yet".to_string())
                .into_any_element();
        }
        if self.meta.binary && !self.full_file {
            return div()
                .flex_1()
                .min_h_0()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.0 * scale))
                .text_color(theme.text_muted)
                .child("Binary file differs".to_string())
                .into_any_element();
        }
        let source = self.active_lines().clone();
        if source.is_empty() {
            let text = if ui.diff_ignore_whitespace {
                "All changes are whitespace-only"
            } else {
                "No changes"
            };
            return div()
                .flex_1()
                .min_h_0()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.0 * scale))
                .text_color(theme.text_muted)
                .child(text.to_string())
                .into_any_element();
        }

        let mode = ui.diff_view_mode.clone();
        let headers_off = !ui.diff_show_headers;
        let wrap_on = ui.diff_wrap && mode != "compare";
        let right_offset = crate::views::panel_layout::right_panel_width(window, ui) + 12.0;
        let card_w = if self.fullscreen {
            window_width - 16.0
        } else {
            window_width - right_offset - 16.0
        };
        let pane_w = card_w / 2.0;
        let mono_font = theme.mono_font();
        let char_w = {
            let probe = "MMMMMMMMMM";
            let run = TextRun {
                len: probe.len(),
                font: mono_font.clone(),
                color: theme.text,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line = window
                .text_system()
                .shape_line(SharedString::from(probe.to_string()), px(12.0 * scale), &[run], None);
            (line.x_for_index(probe.len()).as_f32() / 10.0).max(1.0)
        };
        let cols_inline = (((card_w - INLINE_GUTTER_W * scale - 24.0) / char_w).floor() as i64).max(8) as usize;
        let cols_pane = (((pane_w - GUTTER_W * scale - 24.0) / char_w).floor() as i64).max(8) as usize;

        // Wrapped display texts per source line (only when wrap is on).
        let mut wrapped: HashMap<usize, Vec<String>> = HashMap::new();
        if wrap_on {
            let cols = if mode == "inline" { cols_inline } else { cols_pane };
            for (src, line) in source.iter().enumerate() {
                if line.kind == "hunk" || line.kind == "meta" {
                    continue;
                }
                let key = (src, cols);
                let entry = self.wrap_cache.entry(key).or_insert_with(|| {
                    let text = display_text(body_of(&line.text));
                    wrap_plain(&text, cols)
                });
                wrapped.insert(src, entry.clone());
            }
        }
        let wrapped_rc = Rc::new(wrapped);

        let plan = diffplan::build_split_plan(&source);
        let compare = if mode == "compare" {
            Some(diffplan::build_compare_plan(&plan))
        } else {
            None
        };

        // Visual rows + source→first visual row + plan row→visual row maps.
        let mut rows: Vec<VRow> = Vec::new();
        let mut src_to_visual: HashMap<usize, usize> = HashMap::new();
        let mut plan_to_visual: HashMap<usize, usize> = HashMap::new();
        let mut next_new: Option<usize> = None;
        let mut pending_gap: Option<usize> = None;
        if mode == "inline" {
            for (src, line) in source.iter().enumerate() {
                match line.kind {
                    "hunk" => {
                        if headers_off {
                            if let Some((_, new_start)) = parse_hunk_starts(&line.text) {
                                if let Some(exp) = next_new {
                                    if new_start > exp {
                                        pending_gap = Some(new_start - exp);
                                    }
                                }
                                next_new = Some(new_start);
                            }
                            continue;
                        }
                        if let Some(gap) = pending_gap.take() {
                            rows.push(VRow::Gap { hidden: gap });
                        }
                        src_to_visual.insert(src, rows.len());
                        rows.push(VRow::Inline { src, sub: 0 });
                    }
                    "meta" => {
                        if headers_off && is_diff_header_meta(line) {
                            continue;
                        }
                        if let Some(gap) = pending_gap.take() {
                            rows.push(VRow::Gap { hidden: gap });
                        }
                        src_to_visual.insert(src, rows.len());
                        rows.push(VRow::Inline { src, sub: 0 });
                    }
                    _ => {
                        if let Some(n) = line.new_no {
                            next_new = Some(n as usize + 1);
                        }
                        if let Some(gap) = pending_gap.take() {
                            rows.push(VRow::Gap { hidden: gap });
                        }
                        src_to_visual.entry(src).or_insert(rows.len());
                        let subs = wrapped_rc.get(&src).map(|v| v.len()).unwrap_or(1);
                        for sub in 0..subs {
                            rows.push(VRow::Inline { src, sub });
                        }
                    }
                }
            }
        } else {
            for plan_row in 0..plan.total_rows {
                let srow = diffplan::split_row_at(&plan, &source, plan_row);
                // Compare lists every plan row; each side is drawn as its own continuous run (see `diff_row`).
                if mode == "compare" {
                    // Headers off: the `diff --git`/`index`/`---`/`+++` rows go; they only sit above the first hunk, so the
                    // side runs (anchored at the first visible plan row) skip them too.
                    if headers_off && srow.hunk_header.is_some_and(is_diff_header_meta) {
                        plan_to_visual.insert(plan_row, rows.len().saturating_sub(1));
                        continue;
                    }
                    plan_to_visual.insert(plan_row, rows.len());
                    for index in [srow.left_index, srow.right_index].into_iter().flatten() {
                        src_to_visual.entry(index).or_insert(rows.len());
                    }
                    rows.push(VRow::Compare { row: plan_row });
                    continue;
                }
                if let Some(header) = srow.hunk_header {
                    if header.kind == "hunk" && headers_off {
                        if let Some((_, new_start)) = parse_hunk_starts(&header.text) {
                            if let Some(exp) = next_new {
                                if new_start > exp {
                                    rows.push(VRow::Gap { hidden: new_start - exp });
                                }
                            }
                            next_new = Some(new_start);
                        }
                        plan_to_visual.insert(plan_row, rows.len().saturating_sub(1));
                        continue;
                    }
                    if header.kind == "meta" && headers_off && is_diff_header_meta(header) {
                        plan_to_visual.insert(plan_row, rows.len().saturating_sub(1));
                        continue;
                    }
                    plan_to_visual.insert(plan_row, rows.len());
                    rows.push(if mode == "compare" {
                        VRow::Compare { row: plan_row }
                    } else {
                        VRow::Split { row: plan_row, sub: 0 }
                    });
                    continue;
                }
                if let Some(right) = srow.right {
                    if let Some(n) = right.new_no {
                        next_new = Some(n as usize + 1);
                    }
                }
                plan_to_visual.insert(plan_row, rows.len());
                if let (Some(li), Some(_)) = (srow.left_index, srow.right_index) {
                    src_to_visual.insert(li, rows.len());
                }
                if let Some(ri) = srow.right_index {
                    src_to_visual.entry(ri).or_insert(rows.len());
                }
                if mode == "compare" {
                    rows.push(VRow::Compare { row: plan_row });
                } else {
                    let left_count = srow.left_index.and_then(|i| wrapped_rc.get(&i)).map(|v| v.len()).unwrap_or(1);
                    let right_count = srow.right_index.and_then(|i| wrapped_rc.get(&i)).map(|v| v.len()).unwrap_or(1);
                    for sub in 0..left_count.max(right_count) {
                        rows.push(VRow::Split { row: plan_row, sub });
                    }
                }
            }
        }

        // Change-region visual rows (for the counter jump).
        let change_visual: Vec<usize> = if mode == "inline" {
            plan.change_rows
                .iter()
                .filter_map(|&pr| {
                    // first source line of the plan row
                    let srow = diffplan::split_row_at(&plan, &source, pr);
                    let src = srow.left_index.or(srow.right_index)?;
                    src_to_visual.get(&src).copied()
                })
                .collect()
        } else {
            plan.change_rows.iter().filter_map(|pr| plan_to_visual.get(pr).copied()).collect()
        };

        // Apply pending scroll requests (change counter / find next) recorded by toolbar handlers.
        if self.pending_change_scroll {
            self.pending_change_scroll = false;
            if !change_visual.is_empty() {
                let target = self.change_pos % change_visual.len();
                self.scroll.scroll_to_item(change_visual[target], ScrollStrategy::Center);
            }
        }
        let current_match_src = self.find_matches.get(self.match_pos).copied();
        if self.pending_match_scroll {
            self.pending_match_scroll = false;
            if let Some(src) = current_match_src {
                if let Some(&visual) = src_to_visual.get(&src) {
                    self.scroll.scroll_to_item(visual, ScrollStrategy::Center);
                }
            }
        }

        // Find highlight ranges (byte ranges into the body text, per source line).
        let query = self.find_input.read(cx).value().trim().to_lowercase();
        let mut find_ranges: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
        if !query.is_empty() {
            for &src in &self.find_matches {
                let body = body_of(&source[src].text);
                let ranges = find_byte_ranges(body, &query);
                if !ranges.is_empty() {
                    find_ranges.insert(src, ranges);
                }
            }
        }

        // Hunk ordinals per source line (1-based count of hunk lines up to and including it).
        let mut hunk_ordinals = vec![0usize; source.len()];
        {
            let mut ordinal = 0usize;
            for (src, line) in source.iter().enumerate() {
                if line.kind == "hunk" {
                    ordinal += 1;
                }
                hunk_ordinals[src] = ordinal;
            }
        }

        let hunk_stage = match &self.request.as_ref().map(|r| &r.source) {
            Some(DiffSource::Workdir { staged }) => Some((*staged, *staged)),
            _ => None,
        };

        let file = self.request.as_ref().map(|r| r.file.clone()).unwrap_or_default();
        let stale = self
            .analysis
            .as_ref()
            .is_none_or(|a| !Arc::ptr_eq(&a.lines, &source) || a.file != file);
        if stale {
            let lang = highlight::Lang::for_file(&file);
            self.analysis = Some(DiffAnalysis {
                lines: source.clone(),
                file,
                contexts: Rc::new(highlight::line_contexts(&source, &lang)),
                lang: Rc::new(lang),
                marks: Rc::new(highlight::compute_marks(&source)),
                gaps: Rc::new(hunk_gaps(&source)),
            });
        }
        let analysis = self.analysis.as_ref().expect("analysis built above");

        let snap = DiffSnap {
            source: source.clone(),
            theme: *theme,
            scale,
            rows: Rc::new(rows),
            plan: Some(Rc::new(plan)),
            compare: compare.map(Rc::new),
            mode: mode.clone(),
            contexts: analysis.contexts.clone(),
            lang: analysis.lang.clone(),
            marks: analysis.marks.clone(),
            gaps: analysis.gaps.clone(),
            find: Rc::new(find_ranges),
            find_current: current_match_src,
            wrapped: wrapped_rc,
            full_width: self.full_width_side,
            headers_off,
            hunk_stage,
            hunk_ordinals: Rc::new(hunk_ordinals),
            entity: cx.entity(),
        };
        let count = snap.rows.len();
        let scroll = self.scroll.clone();
        let list_entity = cx.entity();
        let list_snap = snap.clone_snapshot();
        let list = uniform_list("diff-rows", count, move |range, window, _cx| {
            range
                .clone()
                .map(|idx| diff_row(&list_snap, idx, range.start, window, &list_entity).into_any_element())
                .collect::<Vec<_>>()
        })
        .track_scroll(&scroll)
        .w_full()
        .h_full();

        let mut body = div().flex_1().min_h_0().flex().flex_col().bg(theme.canvas);
        if mode != "inline" && !self.full_file {
            body = body.child(self.render_pane_heads(cx, theme, scale, mode == "compare"));
        }
        body = body.child(list);
        body.into_any_element()
    }

    fn render_pane_heads(&self, cx: &mut Context<Self>, theme: &Theme, scale: f32, compare: bool) -> Div {
        let Some(req) = self.request.clone() else {
            return div();
        };
        let (old_label, new_label) = req.source.pane_labels();
        let head = |cx: &mut Context<Self>, side: &str, label: String, is_right: bool, view: &DiffView| {
            let tag_color = if is_right {
                theme::mix(theme.text, theme.green, 0.75)
            } else {
                theme::mix(theme.text, theme.red, 0.75)
            };
            let full = view.full_width_side == Some(is_right);
            let copy_id = format!("diff-copy-{}", if is_right { "r" } else { "l" });
            let full_id = format!("diff-full-{side}");
            let mut row = div()
                .h(px(30.0))
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .pl(px(16.0))
                .pr(px(10.0))
                .when(is_right, |h| h.border_l_1().border_color(theme.line_soft))
                .child(
                    div()
                        .flex_none()
                        .text_size(px(10.0 * scale))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(tag_color)
                        .child(side.to_string()),
                )
                .child(
                    div()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .font(theme.mono_font())
                        .text_size(px(11.0 * scale))
                        .text_color(theme.text_muted)
                        .child(label),
                )
                .child(div().flex_1());
            row = row.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(2.0))
                    .child(pane_icon_btn(cx, copy_id, "lucide/copy", false, theme, move |view, _ev, _w, cx| {
                        view.copy_all(cx, is_right);
                    }))
                    .child(pane_icon_btn(
                        cx,
                        full_id,
                        if full { "lucide/minimize" } else { "lucide/maximize" },
                        full,
                        theme,
                        move |view, _ev, _w, cx| {
                            view.full_width_side = if view.full_width_side == Some(is_right) {
                                None
                            } else {
                                Some(is_right)
                            };
                            view.scroll = UniformListScrollHandle::default();
                            cx.notify();
                        },
                    )),
            );
            row
        };
        let mut row = div()
            .h(px(30.0))
            .flex()
            .items_center()
            .flex_none()
            .border_b_1()
            .border_color(theme.line_soft)
            .bg(theme::mix(theme.diff_bg, theme.surface_0, 0.60))
            .text_size(px(11.0 * scale));
        let ribbon_w = if compare { 16.0 } else { 0.0 };
        if self.full_width_side == Some(false) {
            row = row.child(head(cx, "OLD", old_label, false, self));
        } else if self.full_width_side == Some(true) {
            row = row.child(head(cx, "NEW", new_label, true, self));
        } else {
            row = row
                .child(head(cx, "OLD", old_label, false, self))
                .child(div().w(px(ribbon_w)).flex_none())
                .child(head(cx, "NEW", new_label, true, self));
        }
        row
    }
}

impl DiffSnap {
    fn clone_snapshot(&self) -> Rc<DiffSnap> {
        // The closure needs an owned snapshot; rebuild a cheap shallow clone through Rc sharing of
        // the heavy fields by wrapping the whole struct once at construction (see render_body).
        Rc::new(DiffSnap {
            source: self.source.clone(),
            theme: self.theme,
            scale: self.scale,
            rows: self.rows.clone(),
            plan: self.plan.clone(),
            compare: self.compare.clone(),
            mode: self.mode.clone(),
            contexts: self.contexts.clone(),
            lang: self.lang.clone(),
            gaps: self.gaps.clone(),
            marks: self.marks.clone(),
            find: self.find.clone(),
            find_current: self.find_current,
            wrapped: self.wrapped.clone(),
            full_width: self.full_width,
            headers_off: self.headers_off,
            hunk_stage: self.hunk_stage,
            hunk_ordinals: self.hunk_ordinals.clone(),
            entity: self.entity.clone(),
        })
    }
}

fn wrap_plain(text: &str, cols: usize) -> Vec<String> {
    if cols == 0 || text.is_empty() {
        return vec![text.to_string()];
    }
    let mut out = Vec::new();
    let mut current = String::new();
    let mut current_cols = 0usize;
    for ch in text.chars() {
        if current_cols >= cols {
            out.push(std::mem::take(&mut current));
            current_cols = 0;
        }
        current.push(ch);
        current_cols += 1;
    }
    out.push(current);
    out
}

/// Byte ranges of `query` (already lowercased) inside `body`, matched case-insensitively.
fn find_byte_ranges(body: &str, query: &str) -> Vec<(usize, usize)> {
    let haystack: Vec<(usize, char)> = body.char_indices().collect();
    let lower_body: String = body.to_lowercase();
    let lower_chars: Vec<char> = lower_body.chars().collect();
    let query_chars: Vec<char> = query.chars().collect();
    let mut ranges = Vec::new();
    if query_chars.is_empty() || lower_chars.len() < query_chars.len() {
        return ranges;
    }
    let mut i = 0usize;
    while i + query_chars.len() <= lower_chars.len() {
        if lower_chars[i..i + query_chars.len()] == query_chars[..] {
            let start = haystack.get(i).map(|(b, _)| *b).unwrap_or(body.len());
            let end = haystack
                .get(i + query_chars.len())
                .map(|(b, _)| *b)
                .unwrap_or(body.len());
            ranges.push((start, end));
            i += query_chars.len().max(1);
        } else {
            i += 1;
        }
    }
    ranges
}

/// Byte offset in the tab-expanded display text for a byte offset into the raw line body (`display_text` turns each
/// tab into four spaces).
fn display_offset(body: &str, offset: usize) -> usize {
    let offset = offset.min(body.len());
    offset + body.as_bytes()[..offset].iter().filter(|b| **b == b'\t').count() * 3
}

fn token_color(theme: &Theme, tok: highlight::Tok) -> Hsla {
    match tok {
        highlight::Tok::Comment => theme.tok_comment,
        highlight::Tok::String => theme.tok_string,
        highlight::Tok::Number => theme.tok_number,
        highlight::Tok::Keyword => theme.tok_keyword,
        highlight::Tok::Function => theme.tok_function,
        highlight::Tok::Param => theme.tok_param,
        highlight::Tok::Type => theme.tok_type,
        highlight::Tok::Support => theme.tok_support,
    }
}

/// One diff row's text as runs: syntax colours (`highlight.rs`), word-level change marks, and find hits. `text` is the
/// displayed piece — the whole tab-expanded body, or one wrapped sub-row starting at `display_start` within it.
fn styled_line(
    snap: &DiffSnap,
    src: usize,
    text: &str,
    display_start: usize,
    base_color: Hsla,
    marks: Option<&Vec<(usize, usize)>>,
    find: Option<&Vec<(usize, usize)>>,
) -> StyledText {
    let theme = &snap.theme;
    let line = &snap.source[src];
    let body = body_of(&line.text);
    let display_end = display_start + text.len();
    // Clip a body-offset range to this piece, in piece-local offsets.
    let clip = |start: usize, end: usize| -> Option<(usize, usize)> {
        let s = display_offset(body, start).max(display_start);
        let e = display_offset(body, end).min(display_end);
        (e > s).then(|| (s - display_start, e - display_start))
    };

    let mut colors: Vec<(usize, usize, Hsla)> = Vec::new();
    if line.kind != "hunk" && line.kind != "meta" {
        if let Some((section, state)) = snap.contexts.get(src) {
            for span in highlight::highlight(body, *section, *state, &snap.lang) {
                if let Some((s, e)) = clip(span.start, span.end) {
                    colors.push((s, e, token_color(theme, span.tok)));
                }
            }
        }
    }
    let mut backgrounds: Vec<(usize, usize, Hsla)> = Vec::new();
    if let Some(m) = marks {
        let mark_bg = if line.kind == "del" {
            theme::tint(theme.red, theme.diff_mark_strength)
        } else {
            theme::tint(theme.green, theme.diff_mark_strength)
        };
        backgrounds.extend(m.iter().filter_map(|&(s, e)| clip(s, e)).map(|(s, e)| (s, e, mark_bg)));
    }
    if let Some(f) = find {
        let strong = snap.find_current == Some(src);
        let hit_bg = theme::tint(theme.orange, if strong { 0.55 } else { 0.35 });
        backgrounds.extend(f.iter().filter_map(|&(s, e)| clip(s, e)).map(|(s, e)| (s, e, hit_bg)));
    }
    if colors.is_empty() && backgrounds.is_empty() {
        return StyledText::new(SharedString::from(text.to_string()));
    }

    // Cut the piece at every span edge, then colour each slice from the spans covering it (find hits are pushed last,
    // so they win over change marks).
    let mut cuts: Vec<usize> = vec![0, text.len()];
    for (s, e, _) in colors.iter().chain(backgrounds.iter()) {
        cuts.push(*s);
        cuts.push(*e);
    }
    cuts.retain(|c| text.is_char_boundary(*c));
    cuts.sort_unstable();
    cuts.dedup();
    let font = theme.mono_font();
    let runs = cuts
        .windows(2)
        .map(|w| {
            let (from, to) = (w[0], w[1]);
            let covers = |&&(s, e, _): &&(usize, usize, Hsla)| s <= from && to <= e;
            TextRun {
                len: to - from,
                font: font.clone(),
                color: colors.iter().find(covers).map(|c| c.2).unwrap_or(base_color),
                background_color: backgrounds.iter().rev().find(covers).map(|b| b.2),
                underline: None,
                strikethrough: None,
            }
        })
        .collect::<Vec<_>>();
    StyledText::new(SharedString::from(text.to_string())).with_runs(runs)
}

fn kind_bg(snap: &DiffSnap, kind: &str) -> Hsla {
    let theme = &snap.theme;
    match kind {
        "add" => theme::tint(theme.diff_add, theme.diff_row_tint),
        "del" => theme::tint(theme.diff_del, theme.diff_row_tint),
        "hunk" | "meta" => theme.surface_2,
        _ => theme::with_alpha(theme.canvas, 0.0),
    }
}

/// Line number plus the change marker (`-` red / `+` green) the Vue gutter shows after it.
fn gutter(snap: &DiffSnap, number: Option<u32>, kind: &str) -> Div {
    let theme = &snap.theme;
    let (marker, marker_color) = match kind {
        "add" => ("+", theme.green),
        "del" => ("-", theme.red),
        _ => ("", theme.text_muted),
    };
    let number_color = match kind {
        "add" => theme.green,
        "del" => theme.red,
        _ => theme.text_muted,
    };
    div()
        .w(px(GUTTER_W * snap.scale))
        .flex_none()
        .flex()
        .items_center()
        .font(theme.mono_font())
        .text_size(px(11.0 * snap.scale))
        .child(
            div()
                .flex_1()
                .text_right()
                .text_color(number_color)
                .child(number.map(|n| n.to_string()).unwrap_or_default()),
        )
        .child(
            div()
                .w(px(14.0 * snap.scale))
                .flex_none()
                .text_center()
                .text_color(marker_color)
                .child(marker),
        )
}

fn hunk_stage_button(snap: &DiffSnap, src: usize, entity: &Entity<DiffView>) -> Option<AnyElement> {
    let (_staged_view, unstage) = snap.hunk_stage?;
    let ordinal = snap.hunk_ordinals[src];
    if ordinal == 0 {
        return None;
    }
    let label = if unstage { "Unstage hunk" } else { "Stage hunk" };
    let entity = entity.clone();
    Some(
        div()
            .id(SharedString::from(format!("diff-stage-hunk-{src}")))
            .h(px(18.0))
            .px(px(8.0))
            .rounded_full()
            .flex_none()
            .flex()
            .items_center()
            .cursor_pointer()
            .bg(theme::tint(snap.theme.teal, 0.15))
            .text_size(px(11.0 * snap.scale))
            .text_color(snap.theme.teal)
            .on_click(move |_ev, _w, cx: &mut gpui::App| {
                cx.stop_propagation();
                let _ = entity.update(cx, |view, cx| view.stage_hunk(cx, ordinal));
            })
            .child(label.to_string())
            .into_any_element(),
    )
}

/// `first_visible` is the first row of the visible range: compare mode anchors both sides there.
fn diff_row(snap: &Rc<DiffSnap>, idx: usize, first_visible: usize, window: &mut Window, entity: &Entity<DiffView>) -> AnyElement {
    let theme = &snap.theme;
    let scale = snap.scale;
    let row_h = ROW_H * scale;
    let row = &snap.rows[idx];
    match row {
        VRow::Gap { hidden } => div()
            .id(SharedString::from(format!("diff-gap-{idx}")))
            .h(px(row_h))
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.surface_1)
            .child(
                div()
                    .px(px(8.0))
                    .py(px(1.0))
                    .rounded_full()
                    .bg(theme.surface_2)
                    .text_size(px(11.0 * scale))
                    .text_color(theme.text_muted)
                    .child(gap_label(*hidden)),
            )
            .into_any_element(),
        VRow::Inline { src, sub } => {
            let line = &snap.source[*src];
            let is_hunk = line.kind == "hunk";
            let is_meta = line.kind == "meta";
            let mut row_div = div()
                .id(SharedString::from(format!("diff-line-{idx}")))
                .w_full()
                .h(px(row_h))
                .flex()
                .items_center()
                .bg(kind_bg(snap, line.kind))
                .font(theme.mono_font())
                .text_size(px(12.0 * scale));
            if is_hunk || is_meta {
                row_div = row_div
                    .pl(px(10.0))
                    .text_color(theme.text_muted)
                    .child(line.text.clone());
                if is_hunk {
                    if let Some(btn) = hunk_stage_button(snap, *src, entity) {
                        row_div = row_div.child(div().flex_1()).child(btn);
                    }
                }
                return row_div.into_any_element();
            }
            let show_number = *sub == 0;
            let text = snap
                .wrapped
                .get(src)
                .and_then(|v| v.get(*sub).cloned())
                .unwrap_or_else(|| display_text(body_of(&line.text)));
            let base_color = if line.kind == "ctx" {
                theme.text_secondary
            } else {
                theme.text
            };
            let styled = styled_line(
                snap,
                *src,
                &text,
                wrapped_start(snap, *src, *sub),
                base_color,
                snap.marks.get(src),
                snap.find.get(src),
            );
            row_div = row_div
                .child(inline_gutter(snap, line, show_number))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_color(base_color)
                        .child(styled),
                );
            // Headers-off mode: stage button rides the first changed line of the hunk.
            if *sub == 0 && snap.hunk_stage.is_some() {
                let ordinal = snap.hunk_ordinals[*src];
                // One button per hunk (the Vue view), not one per change block inside it.
                let is_first_changed = snap.source[..*src]
                    .iter()
                    .rev()
                    .take_while(|l| l.kind != "hunk")
                    .all(|l| l.kind != "add" && l.kind != "del");
                if is_first_changed && ordinal > 0 && snap.source[*src].kind != "ctx" {
                    if let Some(btn) = hunk_stage_button(snap, *src, entity) {
                        row_div = row_div.child(btn);
                    }
                }
            }
            row_div.into_any_element()
        }
        VRow::Split { row: plan_row, sub } => {
            let plan = snap.plan.as_ref().expect("split plan");
            let srow = diffplan::split_row_at(plan, &snap.source, *plan_row);
            if let Some(header) = srow.hunk_header {
                return div()
                    .id(SharedString::from(format!("diff-line-{idx}")))
                    .w_full()
                    .h(px(row_h))
                    .flex()
                    .items_center()
                    .pl(px(10.0))
                    .bg(theme.surface_2)
                    .font(theme.mono_font())
                    .text_size(px(12.0 * scale))
                    .text_color(theme.text_muted)
                    .child(header.text.clone())
                    .into_any_element();
            }
            let pane = |snap: &DiffSnap, side_line: Option<&DiffLine>, side_src: Option<usize>, sub: usize, _window: &mut Window| {
                let Some(src) = side_src else {
                    return div().flex_1().min_w_0().h_full();
                };
                let Some(line) = side_line else {
                    return div().flex_1().min_w_0().h_full();
                };
                let number = if line.kind == "del" { line.old_no } else { line.new_no };
                let text = snap
                    .wrapped
                    .get(&src)
                    .and_then(|v| v.get(sub).cloned())
                    .unwrap_or_else(|| display_text(body_of(&line.text)));
                let base_color = if line.kind == "ctx" { theme.text_secondary } else { theme.text };
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .bg(kind_bg(snap, line.kind))
                    .child(gutter(snap, if sub == 0 { number } else { None }, if sub == 0 { line.kind } else { "ctx" }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_color(base_color)
                            .child(styled_line(
                                snap,
                                src,
                                &text,
                                wrapped_start(snap, src, sub),
                                base_color,
                                snap.marks.get(&src),
                                snap.find.get(&src),
                            )),
                    )
            };
            let mut row_div = div()
                .id(SharedString::from(format!("diff-line-{idx}")))
                .w_full()
                .h(px(row_h))
                .flex()
                .items_stretch()
                .font(theme.mono_font())
                .text_size(px(12.0 * scale));
            match snap.full_width {
                Some(false) => {
                    row_div = row_div.child(pane(snap, srow.left, srow.left_index, *sub, window));
                }
                Some(true) => {
                    row_div = row_div.child(pane(snap, srow.right, srow.right_index, *sub, window));
                }
                None => {
                    row_div = row_div
                        .child(pane(snap, srow.left, srow.left_index, *sub, window))
                        .child(div().w(px(1.0)).flex_none().bg(theme.line_soft))
                        .child(pane(snap, srow.right, srow.right_index, *sub, window));
                }
            }
            row_div.into_any_element()
        }
        VRow::Compare { .. } => {
            let plan = snap.plan.as_ref().expect("split plan");
            let compare = snap.compare.as_ref().expect("compare plan");
            // Each side is one continuous run of its own lines (no padding rows), like the Vue compare view: both runs start
            // at that side's offset for the first visible plan row, so they slide past each other across uneven change blocks
            // as the list scrolls. Mapping every plan row on its own repeated lines wherever one side is shorter.
            let anchor_plan_row = match snap.rows.get(first_visible) {
                Some(VRow::Compare { row }) => *row,
                _ => 0,
            };
            let rows_below_anchor = idx.saturating_sub(first_visible);
            let side_row = |side_prefix: &[f64], left: bool| {
                let start = diffplan::compare_side_offset(&plan.prefix, side_prefix, anchor_plan_row as f64).floor() as usize;
                let row = start + rows_below_anchor;
                let side_total = side_prefix.last().copied().unwrap_or(0.0) as usize;
                if row < side_total {
                    Some(diffplan::compare_row_at(plan, &snap.source, side_prefix, left, row))
                } else {
                    None
                }
            };
            let left_row = side_row(&compare.left, true);
            let right_row = side_row(&compare.right, false);
            let headers_off = snap.headers_off;
            let pane = |snap: &DiffSnap, crow: &Option<diffplan::CompareRow>, _window: &mut Window| {
                let Some(crow) = crow else {
                    return div().flex_1().min_w_0().h_full().into_any_element();
                };
                if let Some(header) = crow.hunk_header {
                    // Headers off: the hunk boundary shows the hidden-lines divider, as in the Vue view.
                    let cell = div().flex_1().min_w_0().h_full().flex().items_center();
                    return if headers_off {
                        let hidden = usize::try_from(crow.segment)
                            .ok()
                            .and_then(|s| match plan.segments.get(s) {
                                Some(Segment::Hunk { index }) => snap.gaps.get(index).copied(),
                                _ => None,
                            });
                        let rule = || div().flex_1().h(px(1.0)).bg(theme.line_soft);
                        let mut cell = cell.bg(theme.surface_1).px(px(8.0)).gap(px(6.0)).child(rule());
                        if let Some(hidden) = hidden {
                            cell = cell
                                .child(
                                    div()
                                        .px(px(8.0))
                                        .py(px(1.0))
                                        .rounded_full()
                                        .bg(theme.surface_2)
                                        .font(theme.ui_font())
                                        .text_size(px(11.0 * scale))
                                        .text_color(theme.text_muted)
                                        .child(gap_label(hidden)),
                                )
                                .child(rule());
                        }
                        cell.into_any_element()
                    } else {
                        cell.pl(px(10.0))
                            .bg(theme.surface_2)
                            .text_color(theme.text_muted)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(header.text.clone())
                            .into_any_element()
                    };
                }
                let Some(line) = crow.line else {
                    return div().flex_1().min_w_0().h_full().into_any_element();
                };
                let src = crow.index.unwrap_or(0);
                let number = if line.kind == "del" { line.old_no } else { line.new_no };
                let base_color = if line.kind == "ctx" { theme.text_secondary } else { theme.text };
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .bg(kind_bg(snap, line.kind))
                    .child(gutter(snap, number, line.kind))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_color(base_color)
                            .child(styled_line(
                                snap,
                                src,
                                &display_text(body_of(&line.text)),
                                 0,
                                base_color,
                                snap.marks.get(&src),
                                snap.find.get(&src),
                            )),
                    )
                    .into_any_element()
            };
            // Ribbon colour from the change segment either side is showing on this row.
            let segment_of = |crow: &Option<diffplan::CompareRow>| {
                crow.as_ref()
                    .and_then(|c| usize::try_from(c.segment).ok())
                    .and_then(|s| plan.segments.get(s))
                    .filter(|s| matches!(s, Segment::Change { .. }))
            };
            let ribbon_bg = match segment_of(&left_row).or_else(|| segment_of(&right_row)) {
                Some(Segment::Change { del_len, add_len, .. }) => {
                    if *del_len > 0 && *add_len > 0 {
                        theme::tint(theme.yellow, 0.55)
                    } else if *del_len > 0 {
                        theme::tint(theme.red, 0.55)
                    } else {
                        theme::tint(theme.green, 0.55)
                    }
                }
                _ => theme::with_alpha(theme.canvas, 0.0),
            };
            let mut row_div = div()
                .id(SharedString::from(format!("diff-line-{idx}")))
                .w_full()
                .h(px(row_h))
                .flex()
                .items_stretch()
                .font(theme.mono_font())
                .text_size(px(12.0 * scale));
            match snap.full_width {
                Some(false) => {
                    row_div = row_div.child(pane(snap, &left_row, window));
                }
                Some(true) => {
                    row_div = row_div.child(pane(snap, &right_row, window));
                }
                None => {
                    row_div = row_div
                        .child(pane(snap, &left_row, window))
                        .child(
                            div()
                                .w(px(16.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(div().w(px(6.0)).h(px(row_h * 0.7)).rounded_full().bg(ribbon_bg)),
                        )
                        .child(pane(snap, &right_row, window));
                }
            }
            row_div.into_any_element()
        }
    }
}

/// Display-text byte offset where wrapped sub-row `sub` of source line `src` starts.
fn wrapped_start(snap: &DiffSnap, src: usize, sub: usize) -> usize {
    snap.wrapped
        .get(&src)
        .map(|pieces| pieces.iter().take(sub).map(String::len).sum())
        .unwrap_or(0)
}

/// The hidden-lines divider label (`… 1 unchanged line` / `… N unchanged lines`).
fn gap_label(hidden: usize) -> String {
    if hidden == 1 {
        "⋯ 1 unchanged line".to_string()
    } else {
        format!("⋯ {hidden} unchanged lines")
    }
}

/// Lines hidden before each hunk (keyed by the hunk line's source index): the gap between where the previous hunk
/// ended on the new side and where this one starts.
fn hunk_gaps(source: &[DiffLine]) -> HashMap<usize, usize> {
    let mut gaps = HashMap::new();
    let mut expected = 1usize;
    for (index, line) in source.iter().enumerate() {
        if line.kind == "hunk" {
            if let Some((_, new_start)) = parse_hunk_starts(&line.text) {
                if new_start > expected {
                    gaps.insert(index, new_start - expected);
                }
                expected = new_start;
            }
        } else if let Some(n) = line.new_no {
            expected = n as usize + 1;
        }
    }
    gaps
}

/// Inline gutter: the old and new line numbers side by side (red / green on changed lines), no change marker.
fn inline_gutter(snap: &DiffSnap, line: &DiffLine, show_numbers: bool) -> Div {
    let theme = &snap.theme;
    let column = |number: Option<u32>, color: Hsla| {
        div()
            .flex_1()
            .text_right()
            .pr(px(8.0))
            .text_color(color)
            .child(if show_numbers { number.map(|n| n.to_string()).unwrap_or_default() } else { String::new() })
    };
    let (old_color, new_color) = match line.kind {
        "del" => (theme.red, theme.text_muted),
        "add" => (theme.text_muted, theme.green),
        _ => (theme.text_muted, theme.text_muted),
    };
    div()
        .w(px(INLINE_GUTTER_W * snap.scale))
        .flex_none()
        .flex()
        .items_center()
        .font(theme.mono_font())
        .text_size(px(11.0 * snap.scale))
        .child(column(line.old_no, old_color))
        .child(column(line.new_no, new_color))
        .mr(px(6.0))
}
