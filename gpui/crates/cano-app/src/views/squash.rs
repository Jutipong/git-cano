//! Squash modal (`SquashModal.vue`): the plan's commits collapse into one
//! commit on top of `base`. Before/after cards, an editable message with the
//! 50/72 counter, and a hard block while the worktree is dirty (the plan
//! carries the dirty flag; the core re-checks at squash time).

use std::sync::Arc;

use gpui::prelude::*;
use gpui::{
    AnyElement, Context, Div, Entity, FocusHandle, IntoElement, Render, Window, div, px,
};

use cano_core::state::AppState as CoreState;

use crate::runtime;
use crate::state::feedback::{Feedback, ToastKind};
use crate::state::repo::RepoStore;
use crate::state::ui::UiSettings;
use crate::theme::{self};
use crate::ui::icon::icon;
use crate::ui::text_input::TextInput;

pub struct SquashDeps {
    pub repos: Entity<RepoStore>,
    pub ui: Entity<UiSettings>,
    pub feedback: Entity<Feedback>,
    pub core: Arc<CoreState>,
    pub graph: Entity<crate::views::graph::GraphView>,
}

pub struct SquashModal {
    repos: Entity<RepoStore>,
    ui: Entity<UiSettings>,
    feedback: Entity<Feedback>,
    core: Arc<CoreState>,
    graph: Entity<crate::views::graph::GraphView>,
    open: bool,
    repo: Option<String>,
    plan: Option<cano_core::git::merge::SquashPlan>,
    loading: bool,
    load_seq: u64,
    load_error: Option<String>,
    message_input: Entity<TextInput>,
    focus_handle: FocusHandle,
}

impl SquashModal {
    pub fn new(cx: &mut Context<Self>, deps: SquashDeps) -> SquashModal {
        let message_input = cx.new(|cx| TextInput::new(cx, "Squashed commit message", String::new(), true));
        cx.observe(&message_input, |_, _, cx| cx.notify()).detach();
        SquashModal {
            repos: deps.repos,
            ui: deps.ui,
            feedback: deps.feedback,
            core: deps.core,
            graph: deps.graph,
            open: false,
            repo: None,
            plan: None,
            loading: false,
            load_seq: 0,
            load_error: None,
            message_input,
            focus_handle: cx.focus_handle(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens for the range `target..HEAD` (target = oldest commit to squash).
    pub fn open(&mut self, repo: String, target: String, window: &mut Window, cx: &mut Context<Self>) {
        self.open = true;
        self.repo = Some(repo.clone());
        self.plan = None;
        self.load_error = None;
        self.loading = true;
        self.load_seq += 1;
        let seq = self.load_seq;
        let rx = runtime::core_task(async move {
            cano_core::git::merge::squash_plan(&repo, &target).await
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                if view.load_seq != seq {
                    return;
                }
                view.loading = false;
                match result {
                    Ok(Ok(plan)) => {
                        let message = plan.default_message.clone();
                        view.plan = Some(plan);
                        let input = view.message_input.clone();
                        input.update(cx, |i, cx| i.set_value_programmatic(message, cx));
                    }
                    Ok(Err(e)) => {
                        view.load_error = Some(e);
                    }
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

    fn do_squash(&mut self, cx: &mut Context<Self>) {
        let (Some(repo), Some(plan)) = (self.repo.clone(), self.plan.as_ref()) else {
            return;
        };
        if plan.dirty {
            return;
        }
        let message = self.message_input.read(cx).value().trim().to_string();
        if message.is_empty() {
            self.feedback.update(cx, |fb, _| fb.notify_error("Enter a commit message"));
            cx.notify();
            return;
        }
        let base = plan.base.clone();
        let count = plan.commits.len();
        self.feedback.update(cx, |fb, _| fb.busy = true);
        cx.notify();
        let core = self.core.clone();
        let task_repo = repo.clone();
        let rx = runtime::core_task(async move {
            let result = cano_core::git::merge::squash_commits(&task_repo, &base, &message, &core.undo).await;
            let status = cano_core::git::status::status_for(&task_repo).await.ok();
            Ok::<_, String>((result, status))
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                view.feedback.update(cx, |fb, cx| {
                    fb.busy = false;
                    match &result {
                        Ok(Ok((Ok(_), _))) => {
                            let id = fb.notify_undoable(format!("Squashed {count} commits"), ToastKind::Success);
                            if let Some(preview) = view.core.undo.peek(&repo) {
                                fb.register_undo(id, repo.clone(), preview.id);
                            }
                        }
                        Ok(Ok((Err(e), _))) => fb.notify_error(e.clone()),
                        _ => {}
                    }
                    cx.notify();
                });
                if let Ok(Ok((Ok(_), Some(status)))) = &result {
                    let is_active = view.repos.read(cx).active_path().as_deref() == Some(repo.as_str());
                    view.repos.update(cx, |repos, _| repos.apply_status(status.clone()));
                    if is_active {
                        let graph = view.graph.clone();
                        graph.update(cx, |graph, cx| graph.refresh_log(cx));
                    }
                    view.close(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for SquashModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            return div().into_any_element();
        }
        let theme = theme::active(cx);
        let ui = self.ui.read(cx).clone();
        let scale = (ui.font_size as f32 / 14.0) * (ui.zoom as f32 / 100.0);
        let branch = self
            .repos
            .read(cx)
            .active_tab()
            .map(|t| t.branch.clone())
            .filter(|b| !b.is_empty() && b != "HEAD (detached)")
            .unwrap_or_else(|| "HEAD".to_string());
        let title_text = match &self.plan {
            Some(plan) => format!("Squash {} commits into 1", plan.commits.len()),
            None => "Squash commits".to_string(),
        };

        let mut title_col = div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(9.0))
                    .child(icon("lucide/combine", 17.0, theme.purple))
                    .child(
                        div()
                            .text_size(px(14.0 * scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(title_text),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("squash-close")
                            .size(px(28.0))
                            .rounded_full()
                            .bg(theme::tint(theme.red, 0.08))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(move |style| style.bg(theme::tint(theme.red, 0.18)))
                            .on_click(cx.listener(|view, _ev: &gpui::ClickEvent, _w, cx| view.close(cx)))
                            .child(icon("lucide/x", 14.0, theme.red)),
                    ),
            );
        if let Some(plan) = &self.plan {
            title_col = title_col.child(
                div()
                    .pl(px(26.0))
                    .flex()
                    .items_center()
                    .gap(px(7.0))
                    .text_size(px(11.0 * scale))
                    .text_color(theme.text_muted)
                    .child("Onto".to_string())
                    .child(div().flex_none().size(px(7.0)).rounded_full().bg(theme.blue))
                    .child(
                        div()
                            .flex_none()
                            .px(px(7.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .bg(theme::tint(theme.teal, 0.10))
                            .font(theme.mono_font())
                            .text_size(px(11.0 * scale))
                            .text_color(theme.teal)
                            .child(branch.clone()),
                    )
                    .child(
                        div()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_color(theme.text_secondary)
                            .child(format!(
                                "{} · every commit in between is included",
                                plan.base.chars().take(7).collect::<String>()
                            )),
                    ),
            );
        }
        let header = div()
            .flex_none()
            .px(px(15.0))
            .pt(px(10.0))
            .pb(px(10.0))
            .pr(px(12.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(title_col);

        let body: Div = if self.loading {
            div()
                .px(px(16.0))
                .py(px(14.0))
                .text_size(px(12.0 * scale))
                .text_color(theme.text_muted)
                .child("Loading commits.".to_string())
        } else if let Some(error) = &self.load_error {
            div()
                .px(px(16.0))
                .pb(px(12.0))
                .text_size(px(12.0 * scale))
                .text_color(theme.red)
                .child(error.clone())
        } else if let Some(plan) = &self.plan {
            let message_text = self.message_input.read(cx).value().to_string();
            let first_line = message_text.lines().next().unwrap_or("").trim();
            let first_len = first_line.chars().count();
            let counter_color = if first_len > 72 {
                theme.red
            } else if first_len > 50 {
                theme.orange
            } else {
                theme.text_muted
            };
            let mut before_rows: Vec<AnyElement> = Vec::new();
            for commit in plan.commits.iter().rev() {
                before_rows.push(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .min_h(px(22.0))
                        .child(
                            div()
                                .flex_none()
                                .size(px(9.0))
                                .rounded_full()
                                .border_2()
                                .border_color(theme.purple),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(12.0 * scale))
                                .text_color(theme.text_secondary)
                                .child(commit.subject.clone()),
                        )
                        .child(
                            div()
                                .flex_none()
                                .font(theme.mono_font())
                                .text_size(px(11.0 * scale))
                                .text_color(theme.text_muted)
                                .child(commit.short_hash.clone()),
                        )
                        .into_any_element(),
                );
            }
            let before_card = div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .p(px(10.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(theme.line_soft)
                .bg(theme.surface_0)
                .child(
                    div()
                        .text_size(px(10.0 * scale))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme.text_muted)
                        .child(format!("BEFORE · {}", plan.commits.len())),
                )
                .child(
                    div()
                        .id("squash-before-list")
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .max_h(px(168.0))
                        .overflow_y_scroll()
                        .children(before_rows),
                );
            let arrow = div()
                .flex_none()
                .size(px(32.0))
                .rounded_full()
                .bg(theme::tint(theme.purple, 0.16))
                .flex()
                .items_center()
                .justify_center()
                .child(icon("lucide/arrow-right", 14.0, theme.purple));
            let after_card = div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .p(px(10.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(theme::tint(theme.purple, 0.35))
                .bg(theme::tint(theme.purple, 0.08))
                .child(
                    div()
                        .text_size(px(10.0 * scale))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme.purple)
                        .child("AFTER · 1".to_string()),
                )
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_none()
                                .size(px(11.0))
                                .mt(px(3.0))
                                .rounded_full()
                                .bg(theme.purple),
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
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text)
                                        .child(if first_line.is_empty() {
                                            "Squashed commit".to_string()
                                        } else {
                                            first_line.to_string()
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0 * scale))
                                        .text_color(theme.text_muted)
                                        .child(format!(
                                            "{} {} · +{} −{}",
                                            plan.stats.files,
                                            if plan.stats.files == 1 { "file" } else { "files" },
                                            plan.stats.additions,
                                            plan.stats.deletions
                                        )),
                                ),
                        ),
                );
            let compare = div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .px(px(16.0))
                .pt(px(16.0))
                .child(before_card)
                .child(arrow)
                .child(after_card);
            let hint: AnyElement = if plan.dirty {
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .text_size(px(11.0 * scale))
                    .text_color(theme.orange)
                    .child(icon("lucide/alert-triangle", 12.0, theme.orange))
                    .child("Commit or stash your changes first - the worktree must be clean to squash")
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .text_size(px(11.0 * scale))
                    .text_color(theme.green)
                    .child(icon("lucide/check", 12.0, theme.green))
                    .child("Message starts from the oldest commit · worktree clean")
                    .into_any_element()
            };
            let message_block = div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .px(px(16.0))
                .pt(px(14.0))
                .pb(px(14.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_size(px(11.0 * scale))
                        .text_color(theme.text_muted)
                        .child("Commit message".to_string())
                        .child(
                            div()
                                .text_size(px(11.0 * scale))
                                .text_color(counter_color)
                                .child(format!("{first_len} / 72")),
                        ),
                )
                .child(
                    div()
                        .h(px(64.0))
                        .w_full()
                        .bg(theme.surface_1)
                        .border_1()
                        .border_color(theme.line_soft)
                        .rounded(px(12.0))
                        .px(px(10.0))
                        .py(px(8.0))
                        .text_size(px(12.0 * scale))
                        .text_color(theme.text)
                        .child(self.message_input.clone()),
                )
                .child(hint);
            div().flex().flex_col().child(compare).child(message_block)
        } else {
            div()
        };

        let plan_len = self.plan.as_ref().map(|p| p.commits.len()).unwrap_or(0);
        let dirty = self.plan.as_ref().is_some_and(|p| p.dirty);
        let can_squash = self.plan.is_some() && !dirty && !self.loading && self.load_error.is_none();
        let squash_label = if plan_len > 0 {
            format!("Squash {plan_len} commits")
        } else {
            "Squash".to_string()
        };
        let footer = div()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(8.0))
            .px(px(15.0))
            .py(px(10.0))
            .border_t_1()
            .border_color(theme.line_soft)
            .child(
                div()
                    .id("squash-cancel")
                    .h(px(28.0))
                    .min_w(px(78.0))
                    .px(px(12.0))
                    .rounded_full()
                    .border_1()
                    .border_color(theme.line)
                    .bg(theme.surface_2)
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .text_size(px(12.0 * scale))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text_secondary)
                    .hover(move |style| {
                        style
                            .bg(theme.surface_3)
                            .border_color(theme.text_muted)
                            .text_color(theme.text)
                    })
                    .on_click(cx.listener(|view, _ev: &gpui::ClickEvent, _w, cx| view.close(cx)))
                    .child("Cancel".to_string()),
            )
            .child(
                div()
                    .id("squash-do")
                    .h(px(28.0))
                    .min_w(px(78.0))
                    .px(px(12.0))
                    .rounded_full()
                    .border_1()
                    .border_color(theme.teal_dark)
                    .bg(theme.teal_dark)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.0 * scale))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme::hsla(crate::theme::tokens::scale::ON_ACCENT))
                    .when(can_squash, |b| {
                        b.cursor_pointer().hover(move |style| style.bg(theme.teal).border_color(theme.teal)).on_click(
                            cx.listener(move |view, _ev: &gpui::ClickEvent, _w, cx| {
                                view.do_squash(cx);
                            }),
                        )
                    })
                    .when(!can_squash, |b| b.opacity(0.4))
                    .child(squash_label),
            );

        let card = div()
            .id("squash-card")
            .w(px(560.0f32.min((window.bounds().size.width.as_f32() - 32.0).max(320.0))))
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
            .child(body)
            .child(footer);

        div()
            .id("squash-overlay")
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
