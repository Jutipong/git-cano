//! Squash modal (`SquashModal.vue`): the plan's commits collapse into one
//! commit on top of `base`. Before/after cards, an editable message with the
//! 50/72 counter, and a hard block while the worktree is dirty (the plan
//! carries the dirty flag; the core re-checks at squash time).

use std::sync::Arc;

use gpui::prelude::*;
use gpui::{
    Context, Div, Entity, FocusHandle, IntoElement, Render, Window, div, px,
};

use cano_core::state::AppState as CoreState;

use crate::graph::format::format_commit_date;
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

        let header = div()
            .flex()
            .items_start()
            .gap_3()
            .px(px(20.0))
            .pt(px(16.0))
            .pb(px(10.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(16.0 * scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(match &self.plan {
                                Some(plan) => format!("Squash {} commits", plan.commits.len()),
                                None => "Squash commits".to_string(),
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(12.0 * scale))
                            .text_color(theme.text_muted)
                            .child("Collapse the selected commits into one on top of the base".to_string()),
                    ),
            )
            .child(
                div()
                    .id("squash-close")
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

        let body: Div = if self.loading {
            div()
                .px(px(20.0))
                .py(px(12.0))
                .text_size(px(12.0 * scale))
                .text_color(theme.text_muted)
                .child("Loading squash plan…".to_string())
        } else if let Some(error) = &self.load_error {
            div()
                .px(px(20.0))
                .py(px(12.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(13.0 * scale))
                        .text_color(theme.red)
                        .child(error.clone()),
                )
        } else if let Some(plan) = &self.plan {
            let message_text = self.message_input.read(cx).value().to_string();
            let first_len = message_text.lines().next().unwrap_or("").chars().count();
            let counter_color = if first_len > 72 {
                theme.red
            } else if first_len > 50 {
                theme.orange
            } else {
                theme.text_muted
            };
            let stats_line = format!(
                "{} file{} changed, +{} −{}",
                plan.stats.files,
                if plan.stats.files == 1 { "" } else { "s" },
                plan.stats.additions,
                plan.stats.deletions
            );
            let mut commits_col = div().flex().flex_col().gap(px(2.0));
            for commit in &plan.commits {
                let mut row = div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px(px(8.0))
                    .py(px(4.0))
                    .rounded(px(6.0))
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(1.0))
                            .rounded_full()
                            .bg(theme::tint(theme.yellow, 0.16))
                            .font(theme.mono_font())
                            .text_size(px(11.0 * scale))
                            .text_color(theme.yellow)
                            .flex_none()
                            .child(commit.short_hash.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(12.0 * scale))
                            .text_color(theme.text)
                            .child(commit.subject.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(11.0 * scale))
                            .text_color(theme.text_muted)
                            .flex_none()
                            .child(commit.author.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(11.0 * scale))
                            .text_color(theme.text_muted)
                            .flex_none()
                            .child(format_commit_date(&commit.date)),
                    );
                if let Some(body) = &commit.body {
                    row = row.child(
                        div()
                            .w_full()
                            .text_size(px(11.0 * scale))
                            .text_color(theme.text_muted)
                            .child(body.lines().next().unwrap_or("").to_string()),
                    );
                }
                commits_col = commits_col.child(row);
            }
            let before_card = div()
                .flex_1()
                .rounded(px(10.0))
                .border_1()
                .border_color(theme.line)
                .bg(theme.surface_2)
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(div().text_size(px(11.0 * scale)).font_weight(gpui::FontWeight::SEMIBOLD).text_color(theme.text_muted).child("BEFORE".to_string()))
                .child(div().text_size(px(13.0 * scale)).text_color(theme.text).child(format!("{} commits", plan.commits.len())))
                .child(div().text_size(px(11.0 * scale)).text_color(theme.text_muted).child(stats_line.clone()));
            let after_card = div()
                .flex_1()
                .rounded(px(10.0))
                .border_1()
                .border_color(theme.line)
                .bg(theme.surface_2)
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(div().text_size(px(11.0 * scale)).font_weight(gpui::FontWeight::SEMIBOLD).text_color(theme.text_muted).child("AFTER".to_string()))
                .child(div().text_size(px(13.0 * scale)).text_color(theme.text).child("1 squashed commit".to_string()))
                .child(div().text_size(px(11.0 * scale)).text_color(theme.text_muted).child(stats_line));
            let mut col = div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .px(px(20.0))
                .pb(px(12.0))
                .child(div().flex().gap_3().child(before_card).child(after_card));
            if plan.dirty {
                col = col.child(
                    div()
                        .px(px(12.0))
                        .py(px(8.0))
                        .rounded(px(8.0))
                        .bg(theme::tint(theme.red, 0.12))
                        .text_size(px(12.0 * scale))
                        .text_color(theme.red)
                        .child("Working tree is dirty — commit or stash your changes first.".to_string()),
                );
            }
            col = col
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_1()
                                        .text_size(px(12.0 * scale))
                                        .text_color(theme.text_secondary)
                                        .child("Commit message".to_string()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0 * scale))
                                        .font(theme.mono_font())
                                        .text_color(counter_color)
                                        .child(format!("{first_len} / 72")),
                                ),
                        )
                        .child(
                            div()
                                .h(px(72.0))
                                .w_full()
                                .bg(theme.surface_1)
                                .border_1()
                                .border_color(theme.line)
                                .rounded(px(8.0))
                                .px(px(10.0))
                                .py(px(8.0))
                                .child(self.message_input.clone()),
                        ),
                )
                .child(
                    div()
                        .id("squash-commits")
                        .max_h(px(180.0))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .children([commits_col]),
                );
            col
        } else {
            div()
        };

        let dirty = self.plan.as_ref().is_some_and(|p| p.dirty);
        let can_squash = self.plan.is_some() && !dirty && !self.loading && self.load_error.is_none();
        let footer = div()
            .flex()
            .items_center()
            .gap_2()
            .px(px(20.0))
            .py(px(10.0))
            .border_t_1()
            .border_color(theme.line_soft)
            .child(div().flex_1())
            .child(
                div()
                    .id("squash-cancel")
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
                    .child("Cancel".to_string()),
            )
            .child(
                div()
                    .id("squash-do")
                    .h(px(28.0))
                    .px(px(14.0))
                    .rounded_full()
                    .bg(if can_squash { theme.teal } else { theme.surface_2 })
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .text_size(px(12.0 * scale))
                    .text_color(if can_squash {
                        theme::hsla(crate::theme::tokens::scale::ON_ACCENT)
                    } else {
                        theme.text_muted
                    })
                    .on_click(cx.listener(move |view, _ev: &gpui::ClickEvent, _w, cx| {
                        if can_squash {
                            view.do_squash(cx);
                        }
                    }))
                    .child("Squash".to_string()),
            );

        let card = div()
            .id("squash-card")
            .w(px(640.0f32.min((window.bounds().size.width.as_f32() - 32.0).max(320.0))))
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
