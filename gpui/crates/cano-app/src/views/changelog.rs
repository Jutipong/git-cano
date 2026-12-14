//! What's new modal (`ChangelogModal.vue`): the newest 3.x GitHub releases
//! (never `/releases/latest` — the Electron 1.x line owns that mark) with
//! plain-text release-note sections. The footer downloads/installs through
//! the Phase 8 updater store; the release-list fetch and version comparison
//! live there too (`state/updater.rs`).

use gpui::prelude::*;
use gpui::{
    Context, Div, Entity, FocusHandle, IntoElement, Render, SharedString, Window, div, px,
};

use crate::runtime;
use crate::state::ui::UiSettings;
use crate::state::updater::{
    GhRelease, UpdateStatus, UpdaterStore, compare_versions, fetch_releases, releases_for_app,
};
use crate::theme::{self};
use crate::ui::icon::icon;

fn strip_inline_markdown(line: &str) -> String {
    let mut text = line.to_string();
    // Images carry no text.
    text = strip_link_like(&text, true);
    // Links -> label.
    text = strip_link_like(&text, false);
    // Bare autolinks <https://…> -> URL.
    while let Some(start) = text.find('<') {
        if let Some(end) = text[start..].find('>') {
            let inner = &text[start + 1..start + end];
            if inner.starts_with("http://") || inner.starts_with("https://") {
                text = format!("{}{}{}", &text[..start], inner, &text[start + end + 1..]);
                continue;
            }
        }
        break;
    }
    // Heading / blockquote prefixes.
    let trimmed = text.trim_start_matches(' ').to_string();
    let indent_len = text.len() - trimmed.len();
    let mut t = trimmed.as_str();
    if indent_len <= 3 {
        while t.starts_with('#') {
            t = &t[1..];
        }
        t = t.trim_start_matches(' ');
        if let Some(rest) = t.strip_prefix('>') {
            t = rest.strip_prefix(' ').unwrap_or(rest);
        }
    }
    text = t.to_string();
    // Inline marks.
    text = text.replace("`", "");
    text = text.replace("***", "").replace("**", "").replace("~~", "");
    text = text.replace("__", "");
    // Single * / _ emphasis (rough): drop remaining markers on word-internal runs.
    text = text.replace('*', "");
    // Bullet / checkbox lists -> • marker (numbered keeps its number).
    let (indent, rest) = {
        let ws_len = text.len() - text.trim_start().len();
        (&text[..ws_len], text[ws_len..].trim_start().to_string())
    };
    let bullet = ["- ", "* ", "+ "].iter().find(|m| rest.starts_with(**m));
    let numbered: Option<String> = {
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() && (rest[digits.len()..].starts_with(". ") || rest[digits.len()..].starts_with(") ")) {
            Some(format!("{}. ", digits))
        } else {
            None
        }
    };
    if let Some(marker_len) = bullet.map(|m| m.len()).or_else(|| numbered.as_ref().map(|n| n.len())) {
        let marker = numbered.unwrap_or_else(|| "• ".to_string());
        text = format!("{indent}{marker}{}", &rest[marker_len..]);
    }
    text.trim_end().to_string()
}

fn strip_link_like(text: &str, images: bool) -> String {
    let mut out = text.to_string();
    loop {
        let needle = if images { "![" } else { "[" };
        let Some(start) = out.find(needle) else { break };
        let Some(label_end_rel) = out[start + needle.len()..].find("](") else { break };
        let label_start = start + needle.len();
        let label_end = label_start + label_end_rel;
        let Some(paren_rel) = out[label_end..].find(')') else { break };
        let after = label_end + paren_rel + 1;
        let label = out[label_start..label_end].to_string();
        out = format!(
            "{}{}{}",
            &out[..start],
            if images { "" } else { &label },
            &out[after..]
        );
    }
    out
}

fn strip_code_fences(body: &str) -> String {
    let mut out = String::new();
    let mut in_fence = false;
    for line in body.lines() {
        if line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if !in_fence {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Port of `parseReleaseNotes` (`utils/changelog.ts`): `## Area` →
/// `### Improvements|Bugfixes` → bullet lines, as plain text.
fn parse_release_notes(body: &str) -> Vec<(String, Vec<(String, Vec<String>)>)> {
    let cleaned = strip_code_fences(body);
    let mut sections: Vec<(String, Vec<(String, Vec<String>)>)> = Vec::new();
    for raw in cleaned.lines() {
        let heading_level = raw.trim_start_matches(' ').chars().take_while(|c| *c == '#').count();
        let indent_ok = raw.len() - raw.trim_start_matches(' ').len() <= 3;
        if heading_level > 0 && indent_ok && raw.trim_start_matches('#').starts_with(' ') {
            let title = strip_inline_markdown(raw.trim_start_matches('#').trim());
            if heading_level <= 2 {
                sections.push((title, Vec::new()));
            } else {
                if sections.is_empty() {
                    sections.push((String::new(), Vec::new()));
                }
                sections.last_mut().unwrap().1.push((title, Vec::new()));
            }
            continue;
        }
        // Strip a leading bullet/checkbox marker, then inline markdown.
        let mut stripped = raw.trim_start().to_string();
        for marker in ["- ", "* ", "+ "] {
            if let Some(rest) = stripped.strip_prefix(marker) {
                stripped = rest.trim_start().to_string();
                break;
            }
        }
        if let Some(rest) = stripped.strip_prefix("[ ] ").or_else(|| stripped.strip_prefix("[x] ").or_else(|| stripped.strip_prefix("[X] "))) {
            stripped = rest.trim_start().to_string();
        }
        let text = strip_inline_markdown(&stripped);
        if !text.is_empty() {
            if sections.is_empty() {
                sections.push((String::new(), Vec::new()));
            }
            let section = sections.last_mut().unwrap();
            if section.1.is_empty() {
                section.1.push((String::new(), Vec::new()));
            }
            section.1.last_mut().unwrap().1.push(text);
        }
    }
    sections.retain(|(_, groups)| groups.iter().any(|(_, items)| !items.is_empty()));
    for (_, groups) in &mut sections {
        groups.retain(|(_, items)| !items.is_empty());
    }
    sections
}

pub struct ChangelogDeps {
    pub ui: Entity<UiSettings>,
    pub updater: Entity<UpdaterStore>,
}

pub struct ChangelogModal {
    ui: Entity<UiSettings>,
    updater: Entity<UpdaterStore>,
    open: bool,
    releases: Vec<GhRelease>,
    selected: usize,
    loading: bool,
    load_error: Option<String>,
    load_seq: u64,
    focus_handle: FocusHandle,
}

impl ChangelogModal {
    pub fn new(cx: &mut Context<Self>, deps: ChangelogDeps) -> ChangelogModal {
        ChangelogModal {
            ui: deps.ui,
            updater: deps.updater,
            open: false,
            releases: Vec::new(),
            selected: 0,
            loading: false,
            load_error: None,
            load_seq: 0,
            focus_handle: cx.focus_handle(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = true;
        self.loading = self.releases.is_empty();
        self.load_error = None;
        self.load_seq += 1;
        let seq = self.load_seq;
        let current = env!("CARGO_PKG_VERSION").to_string();
        let rx = runtime::core_task(async move {
            let list = fetch_releases().await?;
            Ok::<_, String>(releases_for_app(list, &current))
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                if view.load_seq != seq {
                    return;
                }
                view.loading = false;
                match result {
                    Ok(Ok(list)) => {
                        // Land on the pending update when one waits, else the newest.
                        let current = env!("CARGO_PKG_VERSION");
                        view.selected = list
                            .iter()
                            .position(|r| compare_versions(&r.tag, current) > 0)
                            .unwrap_or(0);
                        view.releases = list;
                    }
                    Ok(Err(e)) => view.load_error = Some(e),
                    Err(_) => {}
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
}

impl Render for ChangelogModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            return div().into_any_element();
        }
        let theme = theme::active(cx);
        let ui = self.ui.read(cx).clone();
        let scale = (ui.font_size as f32 / 14.0) * (ui.zoom as f32 / 100.0);
        let current = env!("CARGO_PKG_VERSION");

        let mut list = div()
            .id("changelog-list")
            .w(px(190.0))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .p(px(8.0))
            .border_r_1()
            .border_color(theme.line_soft);
        for (idx, release) in self.releases.iter().enumerate() {
            let is_newer = compare_versions(&release.tag, current) > 0;
            let is_installed = compare_versions(&release.tag, current) == 0;
            let selected = idx == self.selected;
            list = list.child(
                div()
                    .id(SharedString::from(format!("changelog-item-{idx}")))
                    .h(px(30.0))
                    .px(px(10.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .bg(if selected { theme.surface_selected } else { theme::hsla(0) })
                    .hover(move |style| style.bg(theme.surface_hover))
                    .text_size(px(12.0 * scale))
                    .font(theme.mono_font())
                    .text_color(if selected { theme.text } else { theme.text_secondary })
                    .on_click(cx.listener(move |view, _ev: &gpui::ClickEvent, _w, cx| {
                        view.selected = idx;
                        cx.notify();
                    }))
                    .child(release.tag.clone())
                    .child(if is_newer {
                        div()
                            .px(px(6.0))
                            .py(px(1.0))
                            .rounded_full()
                            .bg(theme::tint(theme.green, 0.18))
                            .text_size(px(10.0 * scale))
                            .text_color(theme.green)
                            .child("new".to_string())
                            .into_any_element()
                    } else if is_installed {
                        div()
                            .px(px(6.0))
                            .py(px(1.0))
                            .rounded_full()
                            .bg(theme::tint(theme.text_muted, 0.20))
                            .text_size(px(10.0 * scale))
                            .text_color(theme.text_muted)
                            .child("installed".to_string())
                            .into_any_element()
                    } else {
                        div().into_any_element()
                    }),
            );
        }

        let detail: Div = if self.loading {
            div()
                .px(px(20.0))
                .py(px(16.0))
                .text_size(px(12.0 * scale))
                .text_color(theme.text_muted)
                .child("Loading releases…".to_string())
        } else if let Some(error) = &self.load_error {
            div()
                .px(px(20.0))
                .py(px(16.0))
                .text_size(px(12.0 * scale))
                .text_color(theme.red)
                .child(format!("Couldn't load releases ({error})."))
        } else if let Some(release) = self.releases.get(self.selected) {
            let sections = parse_release_notes(&release.body);
            let mut col = div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .px(px(20.0))
                .py(px(14.0));
            let title = if release.name.is_empty() {
                release.tag.clone()
            } else {
                release.name.clone()
            };
            col = col.child(
                div()
                    .text_size(px(15.0 * scale))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child(title),
            );
            if !release.published_at.is_empty() {
                col = col.child(
                    div()
                        .text_size(px(11.0 * scale))
                        .text_color(theme.text_muted)
                        .child(release.published_at.chars().take(10).collect::<String>()),
                );
            }
            for (area, groups) in &sections {
                if !area.is_empty() {
                    col = col.child(
                        div()
                            .pt(px(6.0))
                            .text_size(px(12.0 * scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(area.clone()),
                    );
                }
                for (kind, items) in groups {
                    if !kind.is_empty() {
                        col = col.child(
                            div()
                                .text_size(px(11.0 * scale))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_muted)
                                .child(kind.clone()),
                        );
                    }
                    for item in items {
                        col = col.child(
                            div()
                                .flex()
                                .gap_2()
                                .child(div().text_color(theme.teal).child("•".to_string()))
                                .child(
                                    div()
                                        .flex_1()
                                        .text_size(px(12.0 * scale))
                                        .text_color(theme.text_secondary)
                                        .child(item.clone()),
                                ),
                        );
                    }
                }
            }
            if sections.is_empty() {
                col = col.child(
                    div()
                        .text_size(px(12.0 * scale))
                        .text_color(theme.text_muted)
                        .child("No release notes.".to_string()),
                );
            }
            col
        } else {
            div()
                .px(px(20.0))
                .py(px(16.0))
                .text_size(px(12.0 * scale))
                .text_color(theme.text_muted)
                .child("No 3.x releases yet.".to_string())
        };
        let detail_scroll = div()
            .id("changelog-detail")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .child(detail);

        let has_newer = self
            .releases
            .first()
            .is_some_and(|r| compare_versions(&r.tag, current) > 0);
        let newest = self
            .releases
            .first()
            .map(|r| (r.tag.clone(), r.html_url.clone()));
        let update_label = match &self.updater.read(cx).status {
            UpdateStatus::Downloading { pct, .. } => format!("Downloading {pct}%"),
            UpdateStatus::Downloaded { .. } => "Install & restart".to_string(),
            _ => "Download update".to_string(),
        };
        let footer = div()
            .flex()
            .items_center()
            .gap_2()
            .px(px(20.0))
            .py(px(10.0))
            .border_t_1()
            .border_color(theme.line_soft)
            .child(div().flex_1());
        let footer = if has_newer {
            footer
                .child(
                    div()
                        .id("changelog-later")
                        .h(px(28.0))
                        .px(px(14.0))
                        .rounded_full()
                        .border_1()
                        .border_color(theme.line)
                        .bg(theme.surface_2)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .text_size(px(12.0 * scale))
                        .text_color(theme.text)
                        .hover(move |style| style.bg(theme.surface_hover))
                        .on_click(cx.listener(|view, _ev: &gpui::ClickEvent, _w, cx| view.close(cx)))
                        .child("Later".to_string()),
                )
                .child(
                    div()
                        .id("changelog-download")
                        .h(px(28.0))
                        .px(px(14.0))
                        .rounded_full()
                        .bg(theme.green)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .text_size(px(12.0 * scale))
                        .text_color(theme::hsla(crate::theme::tokens::scale::ON_ACCENT))
                        .on_click(cx.listener(move |view, _ev: &gpui::ClickEvent, _w, cx| {
                            let updater = view.updater.clone();
                            match updater.read(cx).status.clone() {
                                UpdateStatus::Downloaded { .. } => {
                                    updater.update(cx, |store, cx| store.install(cx));
                                }
                                UpdateStatus::Downloading { .. } => {}
                                _ => {
                                    if let Some((tag, html_url)) = &newest {
                                        updater.update(cx, |store, cx| {
                                            store.download(tag.clone(), html_url.clone(), cx)
                                        });
                                    }
                                }
                            }
                        }))
                        .child(update_label),
                )
        } else {
            footer.child(
                div()
                    .id("changelog-close")
                    .h(px(28.0))
                    .px(px(14.0))
                    .rounded_full()
                    .bg(theme.teal)
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .text_size(px(12.0 * scale))
                    .text_color(theme::hsla(crate::theme::tokens::scale::ON_ACCENT))
                    .on_click(cx.listener(|view, _ev: &gpui::ClickEvent, _w, cx| view.close(cx)))
                    .child("Close".to_string()),
            )
        };

        let header = div()
            .flex()
            .items_center()
            .gap_2()
            .px(px(20.0))
            .pt(px(16.0))
            .pb(px(10.0))
            .child(
                div()
                    .flex_1()
                    .text_size(px(16.0 * scale))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child("What's new".to_string()),
            )
            .child(
                div()
                    .id("changelog-x")
                    .size(px(28.0))
                    .rounded_full()
                    .border_1()
                    .border_color(theme.line)
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme.surface_hover))
                    .on_click(cx.listener(|view, _ev: &gpui::ClickEvent, _w, cx| view.close(cx)))
                    .child(icon("lucide/x", 14.0, theme.text_secondary)),
            );

        let content = div()
            .flex_1()
            .min_h_0()
            .flex()
            .child(list)
            .child(detail_scroll);

        let card = div()
            .id("changelog-card")
            .w(px(720.0f32.min((window.bounds().size.width.as_f32() - 32.0).max(320.0))))
            .h(px(520.0f32.min((window.bounds().size.height.as_f32() - 32.0).max(320.0))))
            .flex()
            .flex_col()
            .rounded(px(theme.radius_card.max(12.0)))
            .border_1()
            .border_color(theme.line)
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
            .child(content)
            .child(footer);

        div()
            .id("changelog-overlay")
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
