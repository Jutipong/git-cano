//! Graph settings modal (`GraphSettingsModal.vue`): column toggles, date
//! format presets + custom pattern, a live preview of the first six commits,
//! and the lane-colour palette tiles. Writes go straight to `UiSettings`.

use gpui::prelude::*;
use gpui::{
    ClickEvent, Context, Div, Entity, FocusHandle, IntoElement, Render, SharedString, Window, div, px,
};

use crate::graph::format::format_date_pattern;
use crate::graph::palettes::LANE_PALETTES;
use crate::state::repo::RepoStore;
use crate::state::ui::UiSettings;
use crate::theme::{self, Theme};
use crate::ui::icon::icon;
use crate::ui::text_input::TextInput;
use crate::views::settings::switch;

const DEFAULT_DATE_FORMAT: &str = "dd/MM/yyyy HH:mm";

const DATE_PRESETS: [(&str, &str); 4] = [
    ("Default", "dd/MM/yyyy HH:mm"),
    ("ISO", "yyyy-MM-dd HH:mm"),
    ("US 12-hour", "MM/dd/yy hh:mm a"),
    ("Date only", "dd/MM/yyyy"),
];

pub struct GraphSettingsDeps {
    pub ui: Entity<UiSettings>,
    pub repos: Entity<RepoStore>,
}

pub struct GraphSettingsModal {
    ui: Entity<UiSettings>,
    repos: Entity<RepoStore>,
    open: bool,
    focus_handle: FocusHandle,
    custom_pattern: Entity<TextInput>,
}

impl GraphSettingsModal {
    pub fn new(cx: &mut Context<Self>, deps: GraphSettingsDeps) -> GraphSettingsModal {
        let custom_pattern = cx.new(|cx| TextInput::new(cx, DEFAULT_DATE_FORMAT, String::new(), false));
        let obs = custom_pattern.clone();
        cx.observe(&obs, |_, _, cx| cx.notify()).detach();
        GraphSettingsModal {
            ui: deps.ui,
            repos: deps.repos,
            open: false,
            focus_handle: cx.focus_handle(),
            custom_pattern,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = true;
        let current = self.ui.read(cx).commit_date_format.clone();
        self.custom_pattern
            .update(cx, |i, cx| i.set_value_programmatic(current, cx));
        let handle = self.focus_handle.clone();
        window.focus(&handle, cx);
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.open = false;
        cx.notify();
    }

    fn set_ui(&self, cx: &mut Context<Self>, f: impl FnOnce(&mut UiSettings)) {
        self.ui.update(cx, |ui, _| {
            f(ui);
            ui.save();
        });
        cx.notify();
    }
}

fn pattern_has_token(pattern: &str) -> bool {
    ["yyyy", "yy", "MM", "dd", "HH", "hh", "mm", "ss"].iter().any(|t| pattern.contains(t)) || pattern.contains('a')
}

impl Render for GraphSettingsModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            return div().into_any_element();
        }
        let theme = theme::active(cx);
        let ui = self.ui.read(cx).clone();
        let scale = (ui.font_size as f32 / 14.0) * (ui.zoom as f32 / 100.0);
        let effective_pattern = {
            let custom = self.custom_pattern.read(cx).value().trim().to_string();
            if pattern_has_token(&custom) {
                custom
            } else {
                ui.commit_date_format.trim().to_string()
            }
        };
        let effective_pattern = if effective_pattern.is_empty() {
            DEFAULT_DATE_FORMAT.to_string()
        } else {
            effective_pattern
        };
        let custom_valid = pattern_has_token(self.custom_pattern.read(cx).value());

        // Left column: column toggles (flat, like `.graph-settings-toggle`) + date format cards.
        let entity = cx.entity();
        let section_label = |text: &str| {
            div()
                .text_size(px(10.0 * scale))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(theme.text_muted)
                .px(px(8.0))
                .mb(px(6.0))
                .child(text.to_string())
        };
        let lock_row = |label: &str, theme: &Theme| {
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .px(px(8.0))
                .py(px(6.0))
                .rounded(px(6.0))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(12.0 * scale))
                        .text_color(theme.text_muted)
                        .child(label.to_string()),
                )
                .child(icon("lucide/lock", 13.0, theme.text_muted))
        };
        let mut column_rows: Vec<Div> = Vec::new();
        column_rows.push(lock_row("Graph", &theme));
        column_rows.push(lock_row("Message", &theme));
        for (i, (label, value)) in [
            ("Author", ui.commit_columns.author),
            ("Hash", ui.commit_columns.hash),
            ("Date", ui.commit_columns.date),
        ]
        .into_iter()
        .enumerate()
        {
            let e = entity.clone();
            let sw = switch(cx, &format!("gs-col-{i}"), value, &theme, {
                std::rc::Rc::new(move |_w, cx| {
                    let _ = e.update(cx, |view, cx| match i {
                        0 => view.set_ui(cx, |ui| ui.commit_columns.author = !ui.commit_columns.author),
                        1 => view.set_ui(cx, |ui| ui.commit_columns.hash = !ui.commit_columns.hash),
                        _ => view.set_ui(cx, |ui| ui.commit_columns.date = !ui.commit_columns.date),
                    });
                })
            });
            column_rows.push(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded(px(6.0))
                    .hover(move |style| style.bg(theme.surface_hover))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(12.0 * scale))
                            .text_color(theme.text)
                            .child(label.to_string()),
                    )
                    .child(sw),
            );
        }
        let columns_group = div()
            .flex()
            .flex_col()
            .child(section_label("COLUMNS"))
            .children(column_rows);

        let sample_raw = self
            .repos
            .read(cx)
            .graph
            .commits
            .first()
            .map(|c| c.date.clone())
            .unwrap_or_else(|| "2024-01-15 14:30:00 +0000".to_string());
        let mut preset_rows: Vec<gpui::AnyElement> = Vec::new();
        for (label, pattern) in DATE_PRESETS {
            let active = ui.commit_date_format == pattern;
            let sample = format_date_pattern(&sample_raw, pattern);
            preset_rows.push(
                div()
                    .id(SharedString::from(format!("gs-date-preset-{label}")))
                    .flex()
                    .flex_col()
                    .gap(px(1.0))
                    .px(px(10.0))
                    .py(px(7.0))
                    .rounded(px(9.0))
                    .border_1()
                    .border_color(if active { theme.teal } else { theme.line_soft })
                    .bg(if active {
                        theme::mix(theme.surface_0, theme.teal, 0.10)
                    } else {
                        theme.surface_0
                    })
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme.surface_hover))
                    .on_click(cx.listener(move |view, _ev: &ClickEvent, _w, cx| {
                        view.set_ui(cx, |ui| ui.commit_date_format = pattern.to_string());
                        let input = view.custom_pattern.clone();
                        input.update(cx, |i, cx| i.set_value_programmatic(pattern.to_string(), cx));
                    }))
                    .child(
                        div()
                            .font(theme.mono_font())
                            .text_size(px(12.0 * scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(sample),
                    )
                    .child(
                        div()
                            .font(theme.mono_font())
                            .text_size(px(11.0 * scale))
                            .text_color(theme.text_muted)
                            .child(format!("{label} · {pattern}")),
                    )
                    .into_any_element(),
            );
        }
        preset_rows.push(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .px(px(10.0))
                        .py(px(7.0))
                        .rounded(px(9.0))
                        .border_1()
                        .border_color(theme.line_soft)
                        .bg(theme.surface_0)
                        .child(icon("lucide/pencil", 13.0, theme.text_secondary))
                        .child(
                            div()
                                .text_size(px(12.0 * scale))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                .child("Custom pattern".to_string()),
                        ),
                )
                .child(
                    div()
                        .h(px(32.0))
                        .w_full()
                        .bg(theme.surface_0)
                        .border_1()
                        .border_color(theme.line_soft)
                        .rounded_full()
                        .px(px(12.0))
                        .flex()
                        .items_center()
                        .font(theme.mono_font())
                        .text_size(px(12.0 * scale))
                        .text_color(theme.text)
                        .child(self.custom_pattern.clone()),
                )
                .child(
                    div()
                        .text_size(px(11.0 * scale))
                        .text_color(if custom_valid { theme.text_muted } else { theme.orange })
                        .child(if custom_valid {
                            "yyyy year · yy 2-digit · MM month · dd day · HH 0–23 · hh 1–12 · mm min · ss sec · a AM/PM".to_string()
                        } else {
                            "No date tokens - every row would show this text as is.".to_string()
                        }),
                )
                .into_any_element(),
        );
        // Custom pattern commits live (only when it parses with a token).
        if custom_valid {
            let custom_value = self.custom_pattern.read(cx).value().trim().to_string();
            if custom_value != ui.commit_date_format && !custom_value.is_empty() {
                self.set_ui(cx, |ui| ui.commit_date_format = custom_value);
            }
        }
        let date_group = div()
            .flex()
            .flex_col()
            .child(section_label("DATE FORMAT"))
            .child(div().flex().flex_col().gap(px(6.0)).children(preset_rows));
        let left = div()
            .w(px(250.0))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(columns_group)
            .child(date_group);

        // Right column: preview + lane palettes.
        let palette_colors = crate::graph::palettes::lane_palette_colors(&ui.lane_palette);
        let commits = self.repos.read(cx).graph.commits.clone();
        let mut preview_rows = div().flex().flex_col().gap(px(2.0));
        for commit in commits.iter().take(6) {
            let lane_color = theme::hsla(palette_colors[commit.lane % 10]);
            let mut row = div()
                .flex()
                .items_center()
                .gap_2()
                .px(px(4.0))
                .py(px(5.0))
                .child(div().size(px(8.0)).rounded_full().bg(lane_color).flex_none())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(12.0 * scale))
                        .text_color(theme.text)
                        .child(commit.subject.clone()),
                );
            if ui.commit_columns.author {
                row = row.child(
                    div()
                        .w(px(72.0))
                        .flex_none()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(11.0 * scale))
                        .text_color(theme.text_muted)
                        .child(commit.author.clone()),
                );
            }
            if ui.commit_columns.hash {
                row = row.child(
                    div()
                        .w(px(56.0))
                        .flex_none()
                        .font(theme.mono_font())
                        .text_size(px(11.0 * scale))
                        .text_color(theme.text_muted)
                        .child(commit.short_hash.clone()),
                );
            }
            if ui.commit_columns.date {
                row = row.child(
                    div()
                        .w(px(112.0))
                        .flex_none()
                        .text_size(px(11.0 * scale))
                        .text_color(theme.text_muted)
                        .child(format_date_pattern(&commit.date, &effective_pattern)),
                );
            }
            preview_rows = preview_rows.child(row);
        }
        if commits.is_empty() {
            preview_rows = preview_rows.child(
                div()
                    .text_size(px(12.0 * scale))
                    .text_color(theme.text_muted)
                    .child("No commits loaded yet.".to_string()),
            );
        }
        let preview_head = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(10.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(theme.line_soft)
            .text_size(px(10.0 * scale))
            .font_weight(gpui::FontWeight::BOLD)
            .text_color(theme.text_muted)
            .child(div().w(px(8.0)).flex_none())
            .child(div().flex_1().child("MESSAGE"))
            .when(ui.commit_columns.author, |h| h.child(div().w(px(72.0)).child("AUTHOR")))
            .when(ui.commit_columns.hash, |h| h.child(div().w(px(56.0)).child("HASH")))
            .when(ui.commit_columns.date, |h| h.child(div().w(px(112.0)).child("DATE")));
        let preview_group = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .ml(px(8.0))
                    .text_size(px(10.0 * scale))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(theme.text_muted)
                    .child("PREVIEW".to_string()),
            )
            .child(
                div()
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(theme.line_soft)
                    .bg(theme.surface_0)
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(preview_head)
                    .child(div().p(px(8.0)).child(preview_rows)),
            );

        let active_palette = LANE_PALETTES.iter().find(|p| p.id == ui.lane_palette).unwrap_or(&LANE_PALETTES[0]);
        let mut tiles = div().flex().flex_col().gap(px(8.0));
        for chunk in LANE_PALETTES.chunks(2) {
            let mut tile_row = div().flex().gap(px(8.0));
            for palette in chunk {
                let active = palette.id == ui.lane_palette;
                let pid = palette.id.to_string();
                let mut bars = div().flex().items_center().gap(px(3.0)).flex_none();
                for color in palette.dark.iter().take(4) {
                    bars = bars.child(div().size(px(8.0)).rounded_full().bg(theme::hsla(*color)));
                }
                tile_row = tile_row.child(
                    div()
                        .id(SharedString::from(format!("gs-palette-{}", palette.id)))
                        .flex_1()
                        .px(px(10.0))
                        .py(px(8.0))
                        .rounded(px(9.0))
                        .border_1()
                        .border_color(if active { theme.teal } else { theme.line_soft })
                        .bg(if active {
                            theme::mix(theme.surface_1, theme.teal, 0.10)
                        } else {
                            theme.surface_1
                        })
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .cursor_pointer()
                        .hover(move |style| style.bg(theme.surface_hover))
                        .on_click(cx.listener(move |view, _ev: &ClickEvent, _w, cx| {
                            let pid = pid.clone();
                            view.set_ui(cx, |ui| ui.lane_palette = pid);
                        }))
                        .child(bars)
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(12.0 * scale))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(if active { theme.text } else { theme.text_secondary })
                                .child(palette.label.to_string()),
                        )
                        .child(if active {
                            crate::ui::icon::icon("lucide/check", 13.0, theme.teal).into_any_element()
                        } else {
                            div().into_any_element()
                        }),
                );
            }
            tiles = tiles.child(tile_row);
        }
        let lanes_group = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(11.0 * scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_muted)
                            .child("LANE COLOURS".to_string()),
                    )
                    .child(
                        div()
                            .text_size(px(11.0 * scale))
                            .text_color(theme.text_muted)
                            .child(active_palette.description.to_string()),
                    ),
            )
            .child(tiles);
        let right = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(preview_group)
            .child(lanes_group);

        let body = div()
            .flex()
            .gap(px(16.0))
            .px(px(20.0))
            .pb(px(16.0))
            .child(left)
            .child(right);
        let scroll_body = div()
            .id("graph-settings-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(body);

        let header = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(20.0))
            .pt(px(16.0))
            .pb(px(12.0))
            .child(crate::ui::icon::icon("lucide/history", 17.0, theme.blue))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(14.0 * scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child("Commit history".to_string()),
                    )
                    .child(
                        div()
                            .text_size(px(11.0 * scale))
                            .text_color(theme.text_muted)
                            .child("Applies to every repository".to_string()),
                    ),
            )
            .child(
                div()
                    .id("graph-settings-close")
                    .size(px(28.0))
                    .rounded_full()
                    .bg(theme::tint(theme.red, 0.08))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme::tint(theme.red, 0.18)))
                    .on_click(cx.listener(|view, _ev: &ClickEvent, _w, cx| view.close(cx)))
                    .child(crate::ui::icon::icon("lucide/x", 14.0, theme.red)),
            );

        let reset_btn = div()
            .id("graph-settings-reset")
            .h(px(28.0))
            .px(px(12.0))
            .rounded_full()
            .border_1()
            .border_color(theme.line)
            .bg(theme.surface_2)
            .flex()
            .items_center()
            .gap(px(6.0))
            .cursor_pointer()
            .hover(move |style| {
                style
                    .bg(theme.surface_3)
                    .border_color(theme.text_muted)
                    .text_color(theme.text)
            })
            .text_size(px(12.0 * scale))
            .text_color(theme.text_secondary)
            .on_click(cx.listener(|view, _ev: &ClickEvent, _w, cx| {
                view.set_ui(cx, |ui| {
                    ui.commit_columns = Default::default();
                    ui.commit_date_format = DEFAULT_DATE_FORMAT.to_string();
                    ui.lane_palette = crate::graph::palettes::DEFAULT_LANE_PALETTE.to_string();
                });
                let input = view.custom_pattern.clone();
                input.update(cx, |i, cx| i.set_value_programmatic(DEFAULT_DATE_FORMAT.to_string(), cx));
            }))
            .child(crate::ui::icon::icon("lucide/rotate-ccw", 13.0, theme.text_secondary))
            .child("Reset to defaults".to_string());
        let footer = div()
            .flex()
            .items_center()
            .justify_between()
            .px(px(15.0))
            .py(px(10.0))
            .border_t_1()
            .border_color(theme.line_soft)
            .child(reset_btn)
            .child(
                div()
                    .id("graph-settings-done")
                    .h(px(28.0))
                    .px(px(12.0))
                    .rounded_full()
                    .border_1()
                    .border_color(theme.teal_dark)
                    .bg(theme.teal_dark)
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .hover(move |style| style.bg(theme.teal).border_color(theme.teal))
                    .text_size(px(12.5 * scale))
                    .text_color(theme::hsla(crate::theme::tokens::scale::ON_ACCENT))
                    .on_click(cx.listener(|view, _ev: &ClickEvent, _w, cx| view.close(cx)))
                    .child("Done".to_string()),
            );

        let card = div()
            .id("graph-settings-card")
            .w(px(760.0f32.min((window.bounds().size.width.as_f32() - 32.0).max(320.0))))
            .h(px((window.bounds().size.height.as_f32() * 0.84).clamp(320.0, 610.0)))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(theme.radius_card.max(12.0)))
            .border_1()
            .border_color(theme.line_soft)
            .shadow(vec![
                gpui::BoxShadow::new(px(0.0), px(24.0), theme.shadow).blur_radius(px(80.0)),
            ])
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
            .child(scroll_body)
            .child(footer);

        div()
            .id("graph-settings-overlay")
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
