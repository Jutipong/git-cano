//! Terminal panel chrome (port of `TerminalPanel.vue`, single-pane tabs —
//! split panes are deferred): header with tab pills, + button (per-repo cap),
//! font steppers and hide/maximize/✕; the docked strip floats over the
//! sidebar+graph columns and the expanded overlay rises under the tab bar.
//! Placement (absolute offsets) is computed by the root view; this render
//! fills whatever box it is given.

use gpui::prelude::*;
use gpui::{
    ClickEvent, Context, Div, Hsla, IntoElement, MouseButton, MouseMoveEvent, Render,
    SharedString, Stateful, Window, div, px,
};

use crate::state::feedback::{ConfirmAction, PromptAction, PromptRequest};
use crate::state::terminal::{TerminalTab, TerminalsStore};
use crate::theme::{self, Theme};
use crate::ui::icon::icon;

/// `.segmented` pill used in the terminal header (8px button gap, hairline border, faint fill).
fn term_seg_pill(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.0))
        .p(px(2.0))
        .rounded_full()
        .border_1()
        .border_color(theme.line_soft)
        .bg(theme::tint(theme.surface_hover, 0.45))
}

/// 24x24 icon button for the terminal header actions pill.
fn header_btn<F>(
    cx: &mut Context<TerminalsStore>,
    id: String,
    icon_name: &'static str,
    color: Hsla,
    bg: Hsla,
    hover_bg: Hsla,
    on_click: F,
) -> Stateful<Div>
where
    F: Fn(&mut TerminalsStore, &ClickEvent, &mut Window, &mut Context<TerminalsStore>) + 'static,
{
    div()
        .id(SharedString::from(id))
        .size(px(24.0))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(bg.a > 0.001, |b| b.bg(bg))
        .hover(move |style| style.bg(hover_bg))
        .on_click(cx.listener(on_click))
        .child(icon(icon_name, 15.0, color))
}

/// 24x24 "A-"/"A+" text button for the terminal font stepper pill.
fn font_btn<F>(
    cx: &mut Context<TerminalsStore>,
    id: String,
    label: &'static str,
    theme: &Theme,
    on_click: F,
) -> Stateful<Div>
where
    F: Fn(&mut TerminalsStore, &ClickEvent, &mut Window, &mut Context<TerminalsStore>) + 'static,
{
    div()
        .id(SharedString::from(id))
        .size(px(24.0))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |style| style.bg(theme.surface_hover))
        .on_click(cx.listener(on_click))
        .font(theme.mono_font())
        .text_size(px(12.0))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(theme.text_muted)
        .child(label)
}

impl TerminalsStore {
    fn ask_rename(&self, cx: &mut Context<Self>, repo: &str, tab: &TerminalTab) {
        let label = self.tab_label(tab, cx);
        self.feedback.update(cx, |fb, _| {
            fb.ask_prompt(PromptRequest {
                label: "Rename terminal tab".into(),
                initial: if tab.rename.is_some() { label } else { String::new() },
                placeholder: String::new(),
                confirm_label: "Rename".into(),
                action: PromptAction::RenameTerminalTab {
                    repo: repo.to_string(),
                    terminal_id: tab.id.clone(),
                },
            });
        });
        cx.notify();
    }
}

impl Render for TerminalsStore {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.window_height = window.bounds().size.height.as_f32();
        let theme = theme::active(cx);
        let ui = self.ui.read(cx).clone();
        let scale = (ui.font_size as f32 / 14.0) * (ui.zoom as f32 / 100.0);
        let Some(repo) = self.active_repo(cx) else {
            return div().into_any_element();
        };
        let Some(peeked) = self.peek(&repo) else {
            return div().into_any_element();
        };
        let expanded = peeked.expanded;
        let hidden = peeked.hidden;
        let tabs: Vec<TerminalTab> = peeked.tabs.clone();
        let active_id: Option<String> = peeked.active.clone();
        if hidden || tabs.is_empty() {
            return div().into_any_element();
        }
        struct StateView {
            tabs: Vec<TerminalTab>,
            active: Option<String>,
        }
        let state = StateView {
            tabs,
            active: active_id,
        };

        // Header: tab pills (scrollable) + branch chip, font stepper pill and actions pill.
        let mut tabs_row = div().id("term-tabs").flex_1().min_w_0().flex().items_center().gap(px(4.0)).overflow_x_scroll();
        for tab in &state.tabs {
            let is_active = state.active.as_deref() == Some(tab.id.as_str());
            let label = self.tab_label(tab, cx);
            let repo_c = repo.clone();
            let tab_id = tab.id.clone();
            let close_id = tab.id.clone();
            let close_repo = repo.clone();
            let active_bg = theme::tint(theme.teal, 0.10);
            let mut pill = div()
                .id(SharedString::from(format!("term-tab-{}", tab.id)))
                .group("term-tab")
                .h(px(30.0))
                .min_w(px(120.0))
                .pl(px(11.0))
                .pr(px(5.0))
                .rounded_full()
                .border_1()
                .border_color(if is_active {
                    theme::tint(theme.teal, 0.35)
                } else {
                    theme::with_alpha(theme.surface_0, 0.0)
                })
                .when(is_active, |p| p.bg(active_bg).font_weight(gpui::FontWeight::SEMIBOLD))
                .when(!is_active, |p| p.hover(move |style| style.bg(theme.surface_hover)))
                .flex()
                .items_center()
                .flex_none()
                .cursor_pointer()
                .text_color(if is_active { theme.text } else { theme.text_muted })
                .on_click(cx.listener(move |view, _ev, window, cx| {
                    if view.is_double_click(&tab_id) {
                        if let Some(t) = view.peek(&repo_c).and_then(|s| s.tabs.iter().find(|t| t.id == tab_id).cloned()) {
                            view.ask_rename(cx, &repo_c, &t);
                        }
                        return;
                    }
                    view.activate(cx, window, &repo_c, &tab_id);
                }))
                .child(
                    div()
                        .text_size(px(12.0 * scale))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(label),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("term-tab-close-{}", tab.id)))
                        .group("term-close")
                        .size(px(18.0))
                        .ml(px(6.0))
                        .mr(px(5.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .when(!is_active, |c| c.invisible().group_hover("term-tab", |style| style.visible()))
                        .hover(move |style| style.bg(theme::tint(theme.red, 0.14)))
                        .on_click(cx.listener(move |view, _ev, _w, cx| {
                            cx.stop_propagation();
                            view.feedback.update(cx, |fb, cx| {
                                fb.ask_confirm(
                                    "Close this terminal? Its shell will be ended.",
                                    "Close",
                                    ConfirmAction::KillTerminalTab {
                                        repo: close_repo.clone(),
                                        terminal_id: close_id.clone(),
                                    },
                                );
                                cx.notify();
                            });
                            cx.notify();
                        }))
                        .child(
                            icon("lucide/x", 13.0, theme.text_muted)
                                .group_hover("term-close", move |style| style.text_color(theme.red)),
                        ),
                );
            let _ = &mut pill;
            tabs_row = tabs_row.child(pill);
        }

        let cap = ui.terminal_max_tabs.max(1) as usize;
        let at_cap = state.tabs.len() >= cap;
        let repo_plus = repo.clone();
        tabs_row = tabs_row.child(
            div()
                .id("term-new-tab")
                .group("term-add")
                .size(px(30.0))
                .rounded_full()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(at_cap, |b| b.opacity(0.35))
                .hover(move |style| style.bg(theme.surface_hover))
                .on_click(cx.listener(move |view, _ev, window, cx| {
                    view.create_tab(cx, window, &repo_plus);
                }))
                .child(
                    icon("lucide/plus", 15.0, theme.text_muted)
                        .group_hover("term-add", move |style| style.text_color(theme.green)),
                ),
        );

        let repo_hide = repo.clone();
        let repo_max = repo.clone();
        let repo_close = repo.clone();
        let branch = self
            .repos
            .read(cx)
            .active_tab()
            .and_then(|t| {
                if t.branch.is_empty() || t.branch == "HEAD (detached)" {
                    None
                } else {
                    Some(t.branch.clone())
                }
            });
        let font_pill = term_seg_pill(&theme)
            .child(font_btn(cx, "term-font-down".into(), "A-", &theme, |view, _ev, _w, cx| {
                view.ui.update(cx, |ui, _| {
                    ui.step_terminal_font_size(-1);
                    ui.save();
                });
                cx.notify();
            }))
            .child(font_btn(cx, "term-font-up".into(), "A+", &theme, |view, _ev, _w, cx| {
                view.ui.update(cx, |ui, _| {
                    ui.step_terminal_font_size(1);
                    ui.save();
                });
                cx.notify();
            }));
        let actions_pill = term_seg_pill(&theme)
            .child(header_btn(
                cx,
                "term-hide".into(),
                "lucide/chevron-down",
                theme.green,
                theme::tint(theme.green, 0.08),
                theme::tint(theme.green, 0.18),
                move |view, _ev, _w, cx| {
                    view.hide(cx, &repo_hide);
                },
            ))
            .child(header_btn(
                cx,
                "term-expand".into(),
                if expanded { "lucide/minimize" } else { "lucide/maximize" },
                if expanded { theme.teal } else { theme.text_muted },
                if expanded { theme::tint(theme.teal, 0.12) } else { theme::hsla(0) },
                if expanded { theme::tint(theme.teal, 0.12) } else { theme.surface_hover },
                move |view, _ev, window, cx| {
                    view.toggle_expanded(cx, window, &repo_max);
                },
            ))
            .child(header_btn(
                cx,
                "term-kill-all".into(),
                "lucide/x",
                theme.red,
                theme::tint(theme.red, 0.08),
                theme::tint(theme.red, 0.18),
                move |view, _ev, _w, cx| {
                    view.feedback.update(cx, |fb, cx| {
                        fb.ask_confirm(
                            "Close all terminals in this repository? Their shells will be ended.",
                            "Close all",
                            ConfirmAction::KillRepoTerminals(repo_close.clone()),
                        );
                        cx.notify();
                    });
                    cx.notify();
                },
            ));
        let mut header_actions = div().flex().items_center().gap(px(6.0)).flex_none();
        if let Some(branch) = branch {
            header_actions = header_actions.child(
                div()
                    .flex_none()
                    .h(px(30.0))
                    .px(px(10.0))
                    .rounded_full()
                    .border_1()
                    .border_color(theme.line_soft)
                    .bg(theme::tint(theme.surface_hover, 0.45))
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .text_size(px(11.0 * scale))
                    .text_color(theme.green)
                    .child(icon("lucide/git-branch", 13.0, theme.green))
                    .child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(branch),
                    ),
            );
        }
        header_actions = header_actions.child(font_pill).child(actions_pill);
        let header = div()
            .px(px(10.0))
            .py(px(8.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .flex_none()
            .border_b_1()
            .border_color(theme.line_soft)
            .child(tabs_row)
            .child(header_actions);

        let mut root = div()
            .id("terminal-panel")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .rounded(px(theme.radius_card.max(12.0)))
            .overflow_hidden()
            .border_1()
            .border_color(theme.line_soft)
            .shadow(vec![
                gpui::BoxShadow::new(px(0.0), px(3.0), theme.shadow).blur_radius(px(14.0)),
            ])
            .bg(if ui.terminal_background == "paper" {
                theme::hsla(0xf2ead8ff)
            } else if ui.terminal_background == "soft" {
                theme.surface_1
            } else {
                theme.canvas
            })
            .font(theme.ui_font())
            .text_size(px(13.0 * scale))
            .text_color(theme.text)
            .on_mouse_down(MouseButton::Left, cx.listener(|view, _ev, _w, _cx| {
                // Pressing panel furniture returns the keyboard to the shell.
                let _ = view;
            }))
            .on_mouse_move(cx.listener(|view, ev: &MouseMoveEvent, _w, cx| {
                if view.dragging_splitter {
                    let max_h = (view.window_height - 66.0).max(120.0);
                    let from_bottom = view.window_height - ev.position.y.as_f32();
                    view.height = from_bottom.clamp(120.0, max_h);
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|view, _ev, _w, cx| {
                view.dragging_splitter = false;
                cx.notify();
            }))
            .child(
                // Height splitter (top edge, 6px strip).
                div()
                    .id("term-splitter")
                    .absolute()
                    .top(px(-3.0))
                    .left_0()
                    .right_0()
                    .h(px(6.0))
                    .cursor_ns_resize()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|view, _ev, _w, cx| {
                            view.dragging_splitter = true;
                            cx.notify();
                        }),
                    ),
            )
            .child(header);

        if let Some(active_id) = &state.active
            && let Some(view_entity) = self.view(active_id)
        {
            root = root.child(div().flex_1().min_h_0().w_full().child(view_entity));
        } else {
            root = root.child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.0 * scale))
                    .text_color(theme.text_muted)
                    .child("No terminal — press + or Ctrl+`".to_string()),
            );
        }
        root.into_any_element()
    }
}
