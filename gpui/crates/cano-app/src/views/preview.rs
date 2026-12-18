//! File preview overlay (`FilePreviewModal.vue`): rendered markdown (a subset: headings,
//! paragraphs, lists, code fences, tables, blockquotes, inline code/bold/links), pretty-printed
//! JSON with token colours, and an "Open in browser" action for HTML/PDF. Images are not decoded
//! yet — they show a notice (see gpui-progress.md deviations).

use gpui::prelude::*;
use gpui::{
    AnyElement, ClickEvent, Context, Div, Entity, Hsla, InteractiveText, IntoElement, Render, SharedString, Stateful, StyledText,
    TextRun, Window, div, px,
};

use crate::runtime;
use crate::state::feedback::Feedback;
use crate::state::ui::UiSettings;
use crate::theme::{self, Theme};
use crate::ui::icon::icon;
use crate::views::diff::{DiffSource, is_image_path};

#[derive(Debug, Clone, PartialEq)]
pub struct PreviewRequest {
    pub repo: String,
    pub file: String,
    pub source: DiffSource,
}

pub struct PreviewDeps {
    pub ui: Entity<UiSettings>,
    pub feedback: Entity<Feedback>,
}

struct LoadedContent {
    text: Option<String>,
    binary: bool,
    too_large: bool,
}

pub struct FilePreview {
    ui: Entity<UiSettings>,
    feedback: Entity<Feedback>,
    request: Option<PreviewRequest>,
    content: Option<LoadedContent>,
    loading: bool,
    fullscreen: bool,
    load_seq: u64,
}

impl FilePreview {
    pub fn new(_cx: &mut Context<Self>, deps: PreviewDeps) -> FilePreview {
        FilePreview {
            ui: deps.ui,
            feedback: deps.feedback,
            request: None,
            content: None,
            loading: false,
            fullscreen: false,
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

    pub fn open(&mut self, cx: &mut Context<Self>, request: PreviewRequest) {
        self.request = Some(request.clone());
        self.content = None;
        self.load(cx, request);
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.request = None;
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<Self>, request: PreviewRequest) {
        self.loading = true;
        self.load_seq += 1;
        let seq = self.load_seq;
        let repo = request.repo.clone();
        let file = request.file.clone();
        let source = request.source.clone();
        let rx = runtime::core_task(async move {
            let loaded = match &source {
                DiffSource::Workdir { staged } => {
                    cano_core::git::changes::file_content(&repo, &file, *staged).await
                }
                DiffSource::Commit { hash } => {
                    cano_core::git::commits::commit_file_content(&repo, hash, &file).await
                }
                DiffSource::Stash { hash } => {
                    cano_core::git::files::stash_file_content(&repo, hash, &file).await
                }
            };
            Ok::<_, String>(LoadedContent {
                text: loaded.content,
                binary: loaded.binary,
                too_large: loaded.too_large,
            })
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(loaded)) = rx.await {
                let _ = this.update(cx, |view, cx| {
                    if view.load_seq != seq {
                        return;
                    }
                    view.loading = false;
                    view.content = Some(loaded);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn open_in_browser(&self, cx: &mut Context<Self>) {
        let Some(req) = &self.request else { return };
        match cano_core::open_in::file_for_browser(&req.repo, &req.file) {
            Ok(path) => {
                if let Err(e) = os_open(&path) {
                    self.feedback.update(cx, |feedback, _| feedback.notify_error(e));
                }
            }
            Err(e) => self.feedback.update(cx, |feedback, _| feedback.notify_error(e)),
        }
    }
}

fn os_open(path: &std::path::Path) -> Result<(), String> {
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

pub(crate) fn os_open_url(url: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        // explorer.exe takes the URL as one argument; `cmd /c start` would run anything after a `&` in it.
        std::process::Command::new("explorer.exe")
            .arg(url)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(url)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = url;
        Err("no system opener on this platform".to_string())
    }
}

fn is_browser_path(path: &str) -> bool {
    let lower = path.to_lowercase();
    lower.ends_with(".html") || lower.ends_with(".htm") || lower.ends_with(".pdf")
}

impl Render for FilePreview {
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
        let file_label = if folder.is_empty() {
            name.clone()
        } else {
            format!("{folder}{name}")
        };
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
                    .flex_none()
                    .text_size(px(13.0 * scale))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child("Preview".to_string()),
            )
            .child(
                div()
                    .flex_none()
                    .max_w(px(420.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .px(px(7.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .bg(theme::tint(theme.teal, 0.10))
                    .font(theme.mono_font())
                    .text_size(px(11.0 * scale))
                    .text_color(theme.teal)
                    .child(file_label),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(11.0 * scale))
                    .text_color(theme.text_muted)
                    .child(format!("· {}", preview_source_label(&req.source))),
            )
            .child(div().flex_1());
        if self.loading {
            header = header.child(
                div()
                    .flex_none()
                    .text_size(px(11.0 * scale))
                    .text_color(theme.text_muted)
                    .child("loading…".to_string()),
            );
        }
        if is_browser_path(&req.file) {
            header = header.child(
                div()
                    .id("preview-browser")
                    .h(px(24.0))
                    .px(px(9.0))
                    .rounded_full()
                    .border_1()
                    .border_color(theme.line)
                    .bg(theme.surface_2)
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme.surface_3).border_color(theme.text_muted))
                    .on_click(cx.listener(|view, _ev, _w, cx| view.open_in_browser(cx)))
                    .text_size(px(12.0 * scale))
                    .text_color(theme.text_secondary)
                    .child("Open in browser".to_string()),
            );
        }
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
            .child(header_icon_btn(cx, "preview-fullscreen", if fullscreen { "lucide/minimize" } else { "lucide/maximize" }, false, &theme, |view, _ev, _w, cx| {
                view.toggle_fullscreen(cx)
            }))
            .child(header_icon_btn(cx, "preview-close", "lucide/x", true, &theme, |view, _ev, _w, cx| view.close(cx)));
        header = header.child(actions);

        let body: AnyElement = if self.loading {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.0 * scale))
                .text_color(theme.text_muted)
                .child("Loading preview…".to_string())
                .into_any_element()
        } else {
            match &self.content {
                None => div().into_any_element(),
                Some(loaded) if loaded.too_large => notice(&theme, scale, "File is too large to preview"),
                Some(loaded) if loaded.binary => {
                    if is_image_path(&req.file) {
                        notice(&theme, scale, "Image preview is not rendered yet")
                    } else {
                        notice(&theme, scale, "Binary file")
                    }
                }
                Some(loaded) => {
                    let text = loaded.text.clone().unwrap_or_default();
                    let inner = if is_browser_path(&req.file) {
                        div()
                            .flex()
                            .flex_col()
                            .items_start()
                            .gap_2()
                            .child(div().text_size(px(13.0 * scale)).text_color(theme.text_secondary).child("HTML/PDF files open in your default browser.".to_string()))
                            .into_any_element()
                    } else if req.file.to_lowercase().ends_with(".json") {
                        json_body(window, &theme, scale, &text)
                    } else if is_markdown_path(&req.file) {
                        markdown_body(cx, window, &theme, scale, &text, &req)
                    } else {
                        plain_body(&theme, scale, &text)
                    };
                    div()
                        .id("preview-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .px(px(20.0))
                        .pt(px(16.0))
                        .pb(px(32.0))
                        .child(inner)
                        .into_any_element()
                }
            }
        };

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
        let mut wrap = div().id("preview-overlay").absolute().occlude().child(card);
        wrap = if fullscreen {
            wrap.left(px(0.0)).right(px(0.0)).top(px(0.0)).bottom(px(0.0))
        } else {
            wrap.left(px(6.0)).right(px(right_offset)).top(px(6.0)).bottom(px(6.0))
        };
        wrap.into_any_element()
    }
}

fn notice(theme: &Theme, scale: f32, text: &str) -> AnyElement {
    div()
        .flex_1()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13.0 * scale))
        .text_color(theme.text_muted)
        .child(text.to_string())
        .into_any_element()
}

fn header_icon_btn<F>(
    cx: &mut Context<FilePreview>,
    id: &str,
    icon_name: &'static str,
    danger: bool,
    theme: &Theme,
    on_click: F,
) -> Stateful<Div>
where
    F: Fn(&mut FilePreview, &ClickEvent, &mut Window, &mut Context<FilePreview>) + 'static,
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

/// Preview header context text (`FilePreviewModal.vue` `sourceLabel`).
fn preview_source_label(source: &crate::views::diff::DiffSource) -> String {
    use crate::views::diff::DiffSource;
    let short = |hash: &str| hash.chars().take(7).collect::<String>();
    match source {
        DiffSource::Commit { hash } => format!("commit {}", short(hash)),
        DiffSource::Stash { hash } => format!("stash {}", short(hash)),
        DiffSource::Workdir { .. } => "working tree".to_string(),
    }
}

fn is_markdown_path(path: &str) -> bool {
    let lower = path.to_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown") || lower.ends_with(".mdown")
}

fn plain_body(theme: &Theme, scale: f32, text: &str) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .children(
            text.lines()
                .map(|line| {
                    div()
                        .whitespace_nowrap()
                        .font(theme.mono_font())
                        .text_size(px(12.0 * scale))
                        .text_color(theme.text_secondary)
                        .child(if line.is_empty() { " ".to_string() } else { line.to_string() })
                        .into_any_element()
                })
                .collect::<Vec<_>>(),
        )
        .into_any_element()
}

fn json_body(window: &mut Window, theme: &Theme, scale: f32, text: &str) -> AnyElement {
    let pretty = serde_json::from_str::<serde_json::Value>(text)
        .map(|value| serde_json::to_string_pretty(&value).unwrap_or_else(|_| text.to_string()))
        .unwrap_or_else(|_| text.to_string());
    let rows: Vec<AnyElement> = pretty
        .lines()
        .map(|line| {
            let runs = json_runs(window, theme, line);
            let styled = if runs.len() == 1 && runs[0].len == line.len() {
                StyledText::new(SharedString::from(line.to_string()))
            } else {
                StyledText::new(SharedString::from(line.to_string())).with_runs(runs)
            };
            div()
                .whitespace_nowrap()
                .font(theme.mono_font())
                .text_size(px(12.0 * scale))
                .text_color(theme.text_secondary)
                .child(styled)
                .into_any_element()
        })
        .collect();
    // `.json-preview` sits on the diff background in the Vue modal.
    div().flex().flex_col().p(px(10.0)).rounded(px(8.0)).bg(theme.diff_bg).children(rows).into_any_element()
}

/// Simple JSON line tokenizer: keys (string before `:`) teal, strings green, numbers orange,
/// literals purple — the preview's token palette, approximated.
fn json_runs(window: &mut Window, theme: &Theme, line: &str) -> Vec<TextRun> {
    let style = window.text_style();
    let base_font = style.font();
    let mut runs: Vec<TextRun> = Vec::new();
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    let push = |runs: &mut Vec<TextRun>, from: usize, to: usize, color: Hsla| {
        if to > from {
            runs.push(TextRun {
                len: to - from,
                font: base_font.clone(),
                color,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
        }
    };
    let mut i = 0usize;
    let mut plain_start = 0usize;
    while i < chars.len() {
        let (byte_idx, ch) = chars[i];
        if ch == '"' {
            // string token, honoring escapes
            let mut j = i + 1;
            let mut escaped = false;
            let mut end_byte = line.len();
            while j < chars.len() {
                let (b, c) = chars[j];
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    end_byte = b + 1;
                    break;
                }
                j += 1;
            }
            if i > plain_start {
                push(&mut runs, chars[plain_start].0, byte_idx, style.color);
            }
            let is_key = line[end_byte..].trim_start().starts_with(':');
            push(&mut runs, byte_idx, end_byte, if is_key { theme.teal } else { theme.green });
            i = j + 1;
            plain_start = i;
            let _ = byte_idx;
            continue;
        }
        if ch.is_ascii_digit() || (ch == '-' && i + 1 < chars.len() && chars[i + 1].1.is_ascii_digit()) {
            if i > plain_start {
                push(&mut runs, chars[plain_start].0, byte_idx, style.color);
            }
            let mut j = i;
            while j < chars.len() && (chars[j].1.is_ascii_digit() || matches!(chars[j].1, '.' | 'e' | 'E' | '+' | '-')) {
                j += 1;
            }
            let end = if j < chars.len() { chars[j].0 } else { line.len() };
            push(&mut runs, byte_idx, end, theme.orange);
            i = j;
            plain_start = i;
            continue;
        }
        if line[i..].starts_with("true") || line[i..].starts_with("false") || line[i..].starts_with("null") {
            let word_len = if line[i..].starts_with("true") {
                4
            } else if line[i..].starts_with("false") {
                5
            } else {
                4
            };
            if i > plain_start {
                push(&mut runs, chars[plain_start].0, byte_idx, style.color);
            }
            push(&mut runs, byte_idx, byte_idx + word_len, theme.purple);
            i += word_len;
            plain_start = i;
            continue;
        }
        i += 1;
    }
    if plain_start < chars.len() {
        push(&mut runs, chars[plain_start].0, line.len(), style.color);
    }
    if runs.is_empty() {
        runs.push(TextRun {
            len: line.len(),
            font: base_font,
            color: style.color,
            background_color: None,
            underline: None,
            strikethrough: None,
        });
    }
    runs
}

// ---- markdown subset -------------------------------------------------------

fn flush_paragraph_fn(
    blocks: &mut Vec<AnyElement>,
    paragraph: &mut Vec<String>,
    window: &mut Window,
    theme: &Theme,
    scale: f32,
    req: &PreviewRequest,
) {
    if !paragraph.is_empty() {
        let joined = paragraph.join(" ");
        paragraph.clear();
        blocks.push(
            div()
                .text_size(px(13.0 * scale))
                .text_color(theme.text_secondary)
                .child(inline_runs(window, theme, scale, &joined, req, false))
                .into_any_element(),
        );
    }
}

fn markdown_body(
    cx: &mut Context<FilePreview>,
    window: &mut Window,
    theme: &Theme,
    scale: f32,
    text: &str,
    req: &PreviewRequest,
) -> AnyElement {
    let mut blocks: Vec<AnyElement> = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0usize;
    let mut paragraph: Vec<String> = Vec::new();
    macro_rules! flush_paragraph {
        () => {
            flush_paragraph_fn(&mut blocks, &mut paragraph, window, theme, scale, req)
        };
    }
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            flush_paragraph!();
            i += 1;
            let mut code_lines: Vec<String> = Vec::new();
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                code_lines.push(lines[i].to_string());
                i += 1;
            }
            i += 1; // closing fence (or EOF)
            blocks.push(
                div()
                    .w_full()
                    .my(px(6.0))
                    .px(px(10.0))
                    .py(px(8.0))
                    .rounded(px(8.0))
                    .bg(theme.diff_bg)
                    .flex()
                    .flex_col()
                    .children(
                        code_lines
                            .into_iter()
                            .map(|l| {
                                div()
                                    .whitespace_nowrap()
                                    .font(theme.mono_font())
                                    .text_size(px(12.0 * scale))
                                    .text_color(theme.text_secondary)
                                    .child(if l.is_empty() { " ".to_string() } else { l })
                                    .into_any_element()
                            })
                            .collect::<Vec<_>>(),
                    )
                    .into_any_element(),
            );
            continue;
        }
        if trimmed.is_empty() {
            flush_paragraph!();
            i += 1;
            continue;
        }
        // Table: header row followed by a |---|---| separator.
        if trimmed.starts_with('|') && i + 1 < lines.len() && is_table_separator(lines[i + 1]) {
            flush_paragraph!();
            let header_cells = split_row(line);
            blocks.push(table_row(theme, scale, &header_cells, true, window, req));
            i += 2;
            while i < lines.len() && lines[i].trim().starts_with('|') {
                blocks.push(table_row(theme, scale, &split_row(lines[i]), false, window, req));
                i += 1;
            }
            continue;
        }
        let heading_level = (1..=6).find(|n| trimmed.starts_with(&format!("{} ", "#".repeat(*n))));
        if let Some(level) = heading_level {
            flush_paragraph!();
            let content = trimmed.trim_start_matches('#').trim();
            let size = match level {
                1 => 24.0,
                2 => 20.0,
                3 => 16.0,
                _ => 14.0,
            };
            blocks.push(
                div()
                    .mt(px(10.0))
                    .mb(px(4.0))
                    .text_size(px(size * scale))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child(inline_runs(window, theme, scale, content, req, true))
                    .into_any_element(),
            );
            i += 1;
            continue;
        }
        if trimmed == "---" || trimmed == "***" || trimmed == "___" {
            flush_paragraph!();
            blocks.push(
                div()
                    .w_full()
                    .h(px(1.0))
                    .my(px(8.0))
                    .bg(theme.line)
                    .into_any_element(),
            );
            i += 1;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("> ") {
            flush_paragraph!();
            blocks.push(
                div()
                    .w_full()
                    .pl(px(10.0))
                    .border_l_2()
                    .border_color(theme.teal)
                    .text_size(px(13.0 * scale))
                    .text_color(theme.text_muted)
                    .child(inline_runs(window, theme, scale, rest, req, false))
                    .into_any_element(),
            );
            i += 1;
            continue;
        }
        if let Some((indent, ordered, content)) = list_item(line) {
            flush_paragraph!();
            let marker: AnyElement = if let Some(n) = ordered {
                div()
                    .w(px(20.0))
                    .flex_none()
                    .text_size(px(13.0 * scale))
                    .text_color(theme.text_muted)
                    .child(format!("{n}"))
                    .into_any_element()
            } else {
                div()
                    .w(px(20.0))
                    .flex_none()
                    .flex()
                    .justify_center()
                    .child(div().size(px(5.0)).rounded_full().bg(theme.text_muted))
                    .into_any_element()
            };
            blocks.push(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .pl(px(indent as f32 * 14.0 * scale))
                    .child(marker)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(13.0 * scale))
                            .text_color(theme.text_secondary)
                            .child(inline_runs(window, theme, scale, content, req, false)),
                    )
                    .into_any_element(),
            );
            i += 1;
            continue;
        }
        paragraph.push(trimmed.to_string());
        i += 1;
    }
    flush_paragraph!();
    let _ = cx;
    // `.md-preview`: max-width 860px centered in the preview body.
    div()
        .w_full()
        .flex()
        .justify_center()
        .child(
            div()
                .w_full()
                .max_w(px(860.0))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .children(blocks),
        )
        .into_any_element()
}

fn is_table_separator(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.starts_with('|') && trimmed.contains('-') && trimmed.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

fn split_row(line: &str) -> Vec<String> {
    let trimmed = line.trim().trim_matches('|');
    trimmed.split('|').map(|c| c.trim().to_string()).collect()
}

fn table_row(
    theme: &Theme,
    scale: f32,
    cells: &[String],
    header: bool,
    window: &mut Window,
    req: &PreviewRequest,
) -> AnyElement {
    let mut row = div()
        .w_full()
        .flex()
        .border_b_1()
        .border_color(theme.line_soft);
    if header {
        row = row.border_t_1();
    }
    for cell in cells {
        row = row.child(
            div()
                .flex_1()
                .min_w_0()
                .px(px(8.0))
                .py(px(4.0))
                .text_size(px(12.0 * scale))
                .font_weight(if header { gpui::FontWeight::SEMIBOLD } else { gpui::FontWeight::NORMAL })
                .text_color(if header { theme.text } else { theme.text_secondary })
                .child(inline_runs(window, theme, scale, cell, req, false)),
        );
    }
    row.into_any_element()
}

fn list_item(line: &str) -> Option<(usize, Option<usize>, &str)> {
    let indent = line.len() - line.trim_start().len();
    let trimmed = line.trim_start();
    for prefix in ["- ", "* ", "+ "] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            return Some((indent / 2, None, rest));
        }
    }
    let mut digits = String::new();
    for ch in trimmed.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else {
            break;
        }
    }
    if !digits.is_empty() && trimmed[digits.len()..].starts_with(". ") {
        let n: usize = digits.parse().ok()?;
        return Some((indent / 2, Some(n), &trimmed[digits.len() + 2..]));
    }
    None
}

/// Inline markdown runs: `code`, **bold**, [text](url) links (click opens the system browser).
/// Images render as a muted placeholder (decoded images land with the image follow-up).
fn inline_runs(window: &mut Window, theme: &Theme, scale: f32, text: &str, _req: &PreviewRequest, heading: bool) -> InteractiveText {
    let style = window.text_style();
    // Runs carry their own font, so a parent div's font_weight never reaches them: headings ask for bold here.
    let mut base_font = style.font();
    if heading {
        base_font.weight = gpui::FontWeight::BOLD;
    }
    // The runs describe `display` (markers stripped), so the text handed to GPUI must be `display`, not the raw markdown.
    let mut display = String::with_capacity(text.len());
    let mut runs: Vec<TextRun> = Vec::new();
    let mut links: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    let push = |display: &mut String, runs: &mut Vec<TextRun>, text: &str, font: gpui::Font, color: Hsla, bg: Option<Hsla>| {
        if !text.is_empty() {
            display.push_str(text);
            runs.push(TextRun {
                len: text.len(),
                font,
                color,
                background_color: bg,
                underline: None,
                strikethrough: None,
            });
        }
    };
    let mut rest = text;
    loop {
        let next_code = rest.find('`');
        let next_bold = rest.find("**");
        let next_link = rest.find('[');
        let next_image = rest.find("![");
        let candidates = [next_code, next_bold, next_link, next_image]
            .into_iter()
            .flatten()
            .min()
            .unwrap_or(rest.len());
        if candidates > 0 {
            push(&mut display, &mut runs, &rest[..candidates], base_font.clone(), style.color, None);
            rest = &rest[candidates..];
        }
        if rest.is_empty() {
            break;
        }
        if let Some(end) = rest.strip_prefix('`').and_then(|r| r.find('`')) {
            push(&mut display, &mut runs, &rest[1..1 + end], theme.mono_font(), theme.text, Some(theme.surface_2));
            rest = &rest[end + 2..];
            continue;
        }
        if let Some(after) = rest.strip_prefix("**") {
            if let Some(end) = after.find("**") {
                let mut bold_font = base_font.clone();
                bold_font.weight = gpui::FontWeight::BOLD;
                push(&mut display, &mut runs, &after[..end], bold_font, style.color, None);
                rest = &after[end + 2..];
                continue;
            }
        }
        let is_image = rest.starts_with("![");
        let bracketed = if is_image { &rest[1..] } else { rest };
        if let Some((label, url, consumed)) = markdown_link(bracketed) {
            if is_image {
                push(&mut display, &mut runs, &format!("[image: {label}]"), base_font.clone(), theme.text_muted, None);
            } else {
                let start = display.len();
                push(&mut display, &mut runs, label, base_font.clone(), theme.teal, None);
                links.push((start..display.len(), url.to_string()));
            }
            rest = &bracketed[consumed..];
            continue;
        }
        // plain char fallback
        let first = rest.chars().next().unwrap();
        let len = first.len_utf8();
        push(&mut display, &mut runs, &rest[..len], base_font.clone(), style.color, None);
        rest = &rest[len..];
    }
    let _ = scale;
    let id = SharedString::from(format!("md-inline-{text}"));
    let styled = StyledText::new(SharedString::from(display)).with_runs(runs);
    let (ranges, urls): (Vec<_>, Vec<_>) = links.into_iter().unzip();
    InteractiveText::new(id, styled).on_click(ranges, move |index, _window, _cx| {
        // Like the Vue preview: http(s) links open in the OS browser; relative and mailto links stay inert.
        let url = urls[index].trim();
        if is_external_url(url) {
            if let Err(err) = os_open_url(url) {
                log::warn!(target: "app", "open link failed: {err}");
            }
        }
    })
}

/// `[label](url)` at the start of `text` → (label, url, bytes consumed).
fn markdown_link(text: &str) -> Option<(&str, &str, usize)> {
    let after_open = text.strip_prefix('[')?;
    let close = after_open.find(']')?;
    let after_label = after_open[close..].strip_prefix("](")?;
    let end = after_label.find(')')?;
    Some((&after_open[..close], &after_label[..end], 1 + close + 2 + end + 1))
}

fn is_external_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

#[cfg(test)]
mod tests {
    use super::super::diff::is_previewable_path;
    use super::*;

    #[test]
    fn list_item_parses_bullets_and_numbers() {
        assert_eq!(list_item("- item"), Some((0, None, "item")));
        assert_eq!(list_item("  * nested"), Some((1, None, "nested")));
        assert_eq!(list_item("3. third"), Some((0, Some(3), "third")));
        assert_eq!(list_item("plain text"), None);
    }

    #[test]
    fn table_separator_detected() {
        assert!(is_table_separator("|---|---|"));
        assert!(is_table_separator("| :--- | ---: |"));
        assert!(!is_table_separator("| a | b |"));
    }

    #[test]
    fn markdown_links_parse_and_only_http_opens() {
        assert_eq!(markdown_link("[docs](https://x.dev) tail"), Some(("docs", "https://x.dev", 21)));
        assert_eq!(markdown_link("[a] b [c](d)"), None);
        assert!(is_external_url("HTTPS://example.com"));
        assert!(!is_external_url("mailto:a@b.c"));
        assert!(!is_external_url("./README.md"));
    }

    #[test]
    fn browser_and_preview_paths_classified() {
        assert!(is_browser_path("page.html"));
        assert!(is_browser_path("doc.pdf"));
        assert!(!is_browser_path("readme.md"));
        assert!(is_previewable_path("data.json"));
        assert!(!is_previewable_path("code.rs"));
    }
}
