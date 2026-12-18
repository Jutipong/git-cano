//! Interactive rebase editor (`RebaseEditor.vue`): the todo plan for
//! `base..HEAD` with per-row commands (click the command chip to cycle
//! pick → reword → squash → fixup → edit → drop; Vue uses a `<select>`),
//! editable messages for reword/squash rows, move up/down, a live result
//! preview (`previewRebase` port) and the orphan-fold guard. The repo is
//! pinned at open time — the rebase never runs against a later active tab.
//!
//! The rebase itself runs headless through the plan file + this binary's
//! `--git-cano-rebase-editor` mode (Phase 0); pauses surface through the
//! Changes panel's Continue/Abort banner.

use std::sync::Arc;

use gpui::prelude::*;
use gpui::{
    Context, Entity, FocusHandle, Hsla, IntoElement, Render, SharedString, Window, div, px,
};

use cano_core::state::AppState as CoreState;

use crate::runtime;
use crate::state::feedback::{Feedback, ToastKind};
use crate::state::repo::RepoStore;
use crate::state::ui::UiSettings;
use crate::theme::{self, Theme};
use crate::ui::icon::icon;
use crate::ui::text_input::TextInput;

const COMMANDS: [&str; 6] = ["pick", "reword", "squash", "fixup", "edit", "drop"];

struct PlanEntry {
    command: &'static str,
    hash: String,
    short_hash: String,
    subject: String,
    message_input: Entity<TextInput>,
}

struct ResultCommit {
    key: String,
    subject: String,
    count: usize,
    reworded: bool,
    pauses: bool,
}

/// Port of `previewRebase` (`utils/rebaseResult.ts`): rows oldest-first;
/// squash/fixup fold into the previous kept commit; drop disappears.
fn preview_rebase(rows: &[(String, String, String, String)]) -> (Vec<ResultCommit>, bool) {
    // rows: (command, short_hash, subject, message)
    let mut commits: Vec<ResultCommit> = Vec::new();
    let mut orphan = false;
    for (command, short_hash, subject, message) in rows {
        if command == "drop" {
            continue;
        }
        if command == "squash" || command == "fixup" {
            match commits.last_mut() {
                Some(current) => {
                    current.count += 1;
                    if command == "squash" {
                        current.reworded = true;
                    }
                }
                None => orphan = true,
            }
            continue;
        }
        let reworded = command == "reword";
        commits.push(ResultCommit {
            key: short_hash.clone(),
            subject: if reworded && !message.trim().is_empty() {
                message.trim().to_string()
            } else {
                subject.clone()
            },
            count: 1,
            reworded,
            pauses: command == "edit",
        });
    }
    commits.reverse();
    (commits, orphan)
}

fn describe_result(commit: &ResultCommit) -> String {
    let mut parts = vec![if commit.count > 1 {
        format!("{} commits → 1", commit.count)
    } else {
        commit.key.clone()
    }];
    if commit.reworded {
        parts.push("new message".to_string());
    }
    if commit.pauses {
        parts.push("pauses to amend".to_string());
    }
    if parts.len() == 1 {
        parts.push("unchanged".to_string());
    }
    parts.join(" · ")
}

pub struct RebaseDeps {
    pub repos: Entity<RepoStore>,
    pub ui: Entity<UiSettings>,
    pub feedback: Entity<Feedback>,
    pub core: Arc<CoreState>,
    pub graph: Entity<crate::views::graph::GraphView>,
}

pub struct RebaseEditor {
    repos: Entity<RepoStore>,
    ui: Entity<UiSettings>,
    feedback: Entity<Feedback>,
    core: Arc<CoreState>,
    graph: Entity<crate::views::graph::GraphView>,
    open: bool,
    repo: Option<String>,
    base_ref: String,
    entries: Vec<PlanEntry>,
    loading: bool,
    load_error: Option<String>,
    running: bool,
    load_seq: u64,
    focus_handle: FocusHandle,
}

impl RebaseEditor {
    pub fn new(cx: &mut Context<Self>, deps: RebaseDeps) -> RebaseEditor {
        RebaseEditor {
            repos: deps.repos,
            ui: deps.ui,
            feedback: deps.feedback,
            core: deps.core,
            graph: deps.graph,
            open: false,
            repo: None,
            base_ref: String::new(),
            entries: Vec::new(),
            loading: false,
            load_error: None,
            running: false,
            load_seq: 0,
            focus_handle: cx.focus_handle(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens the plan for `base..HEAD` in the active repo (pinned now).
    pub fn open_manual(&mut self, base_ref: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(repo) = self.repos.read(cx).active_path() else {
            return;
        };
        self.open = true;
        self.repo = Some(repo.clone());
        self.base_ref = base_ref.clone();
        self.entries = Vec::new();
        self.load_error = None;
        self.loading = true;
        self.load_seq += 1;
        let seq = self.load_seq;
        let rx = runtime::core_task(async move {
            cano_core::git::merge::rebase_plan(&repo, &base_ref).await
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                if view.load_seq != seq {
                    return;
                }
                view.loading = false;
                match result {
                    Ok(Ok(commits)) => {
                        view.entries = commits
                            .into_iter()
                            .map(|commit| {
                                let subject = commit.subject.clone();
                                let message_input = cx.new(|cx| {
                                    TextInput::new(cx, &subject, subject.clone(), false)
                                });
                                cx.observe(&message_input, |_, _, cx| cx.notify()).detach();
                                PlanEntry {
                                    command: "pick",
                                    hash: commit.hash,
                                    short_hash: commit.short_hash,
                                    subject,
                                    message_input,
                                }
                            })
                            .collect();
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
        if self.running {
            return;
        }
        self.open = false;
        cx.notify();
    }

    fn move_entry(&mut self, cx: &mut Context<Self>, index: usize, delta: i32) {
        let target = index as i32 + delta;
        if target < 0 || target as usize >= self.entries.len() {
            return;
        }
        self.entries.swap(index, target as usize);
        cx.notify();
    }

    fn cycle_command(&mut self, cx: &mut Context<Self>, index: usize) {
        if let Some(entry) = self.entries.get_mut(index) {
            let pos = COMMANDS.iter().position(|c| *c == entry.command).unwrap_or(0);
            entry.command = COMMANDS[(pos + 1) % COMMANDS.len()];
        }
        cx.notify();
    }

    fn result(&self, cx: &Context<Self>) -> (Vec<ResultCommit>, bool) {
        let rows: Vec<(String, String, String, String)> = self
            .entries
            .iter()
            .map(|e| {
                (
                    e.command.to_string(),
                    e.short_hash.clone(),
                    e.subject.clone(),
                    e.message_input.read(cx).value().to_string(),
                )
            })
            .collect();
        preview_rebase(&rows)
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        let (Some(repo), entries) = (self.repo.clone(), &self.entries) else {
            return;
        };
        if entries.is_empty() || self.running {
            return;
        }
        let (commits, orphan) = self.result(cx);
        if orphan || commits.is_empty() {
            return;
        }
        let plan: Vec<cano_core::git::merge::RebaseEntry> = self
            .entries
            .iter()
            .map(|e| cano_core::git::merge::RebaseEntry {
                command: e.command.to_string(),
                hash: e.hash.clone(),
                message: Some(e.message_input.read(cx).value().trim().to_string()),
            })
            .collect();
        let base_ref = self.base_ref.clone();
        self.running = true;
        self.load_error = None;
        self.feedback.update(cx, |fb, _| fb.busy = true);
        cx.notify();
        let core = self.core.clone();
        let task_repo = repo.clone();
        let rx = runtime::core_task(async move {
            cano_core::git::merge::start_interactive_rebase(&task_repo, &base_ref, &plan, &core.rebases, &core.undo).await
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                view.running = false;
                view.feedback.update(cx, |fb, cx| {
                    fb.busy = false;
                    match &result {
                        Ok(Ok(outcome)) => {
                            if outcome.completed {
                                let id = fb.notify_undoable(outcome.message.clone(), ToastKind::Success);
                                if let Some(preview) = view.core.undo.peek(&repo) {
                                    fb.register_undo(id, repo.clone(), preview.id);
                                }
                            } else {
                                fb.notify(outcome.message.clone(), Some(ToastKind::Warning));
                            }
                        }
                        Ok(Err(e)) => {
                            fb.notify_error(e.clone());
                        }
                        Err(_) => {}
                    }
                    cx.notify();
                });
                // Refresh status + log in every outcome (paused leaves the banner state).
                let dir = repo.clone();
                let rx2 = runtime::core_task(async move {
                    cano_core::git::status::status_for(&dir).await
                });
                cx.spawn(async move |this, cx| {
                    if let Ok(Ok(status)) = rx2.await {
                        let _ = this.update(cx, |view, cx| {
                            let is_active = view.repos.read(cx).active_path().as_deref() == Some(repo.as_str());
                            view.repos.update(cx, |repos, _| repos.apply_status(status));
                            if is_active {
                                let graph = view.graph.clone();
                                graph.update(cx, |graph, cx| graph.refresh_log(cx));
                            }
                            cx.notify();
                        });
                    }
                })
                .detach();
                if matches!(&result, Ok(Ok(_))) {
                    view.open = false;
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn command_color(command: &str, theme: &Theme) -> Hsla {
    match command {
        "pick" => theme.text_secondary,
        "reword" => theme.blue,
        "squash" => theme.purple,
        "fixup" => theme.orange,
        "edit" => theme.green,
        _ => theme.red,
    }
}

impl Render for RebaseEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            return div().into_any_element();
        }
        let theme = theme::active(cx);
        let ui = self.ui.read(cx).clone();
        let scale = (ui.font_size as f32 / 14.0) * (ui.zoom as f32 / 100.0);
        let card_w = 800.0f32.min((window.bounds().size.width.as_f32() - 32.0).max(320.0));
        let plan_w = card_w * 1.3 / 2.3;
        let card_h = (192.0 + self.entries.len().max(1) as f32 * 46.0)
            .clamp(260.0, (window.bounds().size.height.as_f32() * 0.84).max(320.0));
        let (result_commits, orphan_fold) = self.result(cx);
        let can_start = !self.entries.is_empty() && !self.running && !orphan_fold && !result_commits.is_empty();

        let header = div()
            .flex()
            .items_center()
            .gap(px(9.0))
            .px(px(15.0))
            .py(px(12.0))
            .border_b_1()
            .border_color(theme.line_soft)
            .child(icon("lucide/git-branch", 17.0, theme.teal))
            .child(
                div()
                    .text_size(px(14.0 * scale))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text)
                    .child("Interactive rebase onto".to_string()),
            )
            .child(
                div()
                    .px(px(7.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .bg(theme::tint(theme.teal, 0.10))
                    .font(theme.mono_font())
                    .text_size(px(11.0 * scale))
                    .text_color(theme.teal)
                    .child(self.base_ref.clone()),
            )
            .child(div().flex_1())
            .child(
                div()
                    .px(px(8.0))
                    .py(px(2.0))
                    .rounded_full()
                    .bg(theme::tint(theme.teal, 0.14))
                    .text_size(px(11.0 * scale))
                    .text_color(theme.teal)
                    .child(format!("{} commits → {}", self.entries.len(), result_commits.len())),
            )
            .child(
                div()
                    .id("rebase-close")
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
            );

        let mut body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col();
        if let Some(error) = &self.load_error {
            body = body.child(
                div()
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(8.0))
                    .bg(theme::tint(theme.red, 0.12))
                    .text_size(px(12.0 * scale))
                    .text_color(theme.red)
                    .child(error.clone()),
            );
        }
        if self.loading {
            body = body.child(
                div()
                    .text_size(px(12.0 * scale))
                    .text_color(theme.text_muted)
                    .child("Loading commits…".to_string()),
            );
        } else if self.entries.is_empty() && self.load_error.is_none() {
            body = body.child(
                div()
                    .text_size(px(12.0 * scale))
                    .text_color(theme.text_muted)
                    .child(format!("No commits between HEAD and {}", self.base_ref)),
            );
        } else if !self.entries.is_empty() {
            let mut plan_list = div()
                .id("rebase-plan-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(2.0));
            for (index, entry) in self.entries.iter().enumerate() {
                let dropped = entry.command == "drop";
                let editable = entry.command == "reword" || entry.command == "squash";
                let cmd_color = command_color(entry.command, &theme);
                let row = div()
                    .group("rebase-row")
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .min_h(px(34.0))
                    .px(px(8.0))
                    .pl(px(10.0))
                    .rounded_full()
                    .hover(move |style| style.bg(theme.surface_3))
                    .child(
                        div()
                            .id(SharedString::from(format!("rebase-cmd-{index}")))
                            .w(px(70.0))
                            .h(px(22.0))
                            .flex_none()
                            .rounded_full()
                            .border_1()
                            .border_color(theme::tint(cmd_color, 0.38))
                            .bg(theme::tint(cmd_color, 0.14))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(11.0 * scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(cmd_color)
                            .cursor_pointer()
                            .on_click(cx.listener(move |view, _ev: &gpui::ClickEvent, _w, cx| {
                                view.cycle_command(cx, index);
                            }))
                            .child(entry.command.to_string()),
                    )
                    .child(if editable {
                        div()
                            .flex_1()
                            .min_w_0()
                            .h(px(24.0))
                            .bg(theme.surface_1)
                            .border_1()
                            .border_color(theme.line_soft)
                            .rounded_full()
                            .px(px(10.0))
                            .flex()
                            .items_center()
                            .text_size(px(12.0 * scale))
                            .text_color(theme.text)
                            .child(entry.message_input.clone())
                            .into_any_element()
                    } else {
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(12.0 * scale))
                            .text_color(if dropped {
                                theme.text_muted
                            } else {
                                theme.text
                            })
                            .child(entry.subject.clone())
                            .into_any_element()
                    })
                    .child(
                        div()
                            .font(theme.mono_font())
                            .text_size(px(11.0 * scale))
                            .text_color(theme.text_muted)
                            .flex_none()
                            .child(entry.short_hash.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.0))
                            .flex_none()
                            .invisible()
                            .group_hover("rebase-row", |style| style.visible())
                            .child(
                                div()
                                    .id(SharedString::from(format!("rebase-up-{index}")))
                                    .size(px(22.0))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(move |style| style.bg(theme.surface_hover))
                                    .on_click(cx.listener(move |view, _ev: &gpui::ClickEvent, _w, cx| {
                                        view.move_entry(cx, index, -1);
                                    }))
                                    .child(icon("lucide/arrow-up", 12.0, if index == 0 { theme.text_muted } else { theme.text_secondary })),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("rebase-down-{index}")))
                                    .size(px(22.0))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(move |style| style.bg(theme.surface_hover))
                                    .on_click(cx.listener(move |view, _ev: &gpui::ClickEvent, _w, cx| {
                                        view.move_entry(cx, index, 1);
                                    }))
                                    .child(icon("lucide/arrow-down", 12.0, theme.text_secondary)),
                            ),
                    );
                plan_list = plan_list.child(row);
            }
            let plan_pane = div()
                .w(px(plan_w))
                .flex_none()
                .min_h_0()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .px(px(10.0))
                .py(px(10.0))
                .border_r_1()
                .border_color(theme.line_soft)
                .child(
                    div()
                        .px(px(8.0))
                        .pb(px(4.0))
                        .text_size(px(10.0 * scale))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme.text_muted)
                        .child("PLAN".to_string()),
                )
                .child(plan_list);

            let total_result = result_commits.len();
            let mut result_list = div().flex().flex_col();
            for (i, commit) in result_commits.iter().enumerate() {
                let is_last = i + 1 == total_result;
                result_list = result_list.child(
                    div()
                        .relative()
                        .flex()
                        .items_start()
                        .gap(px(10.0))
                        .pb(px(if is_last { 0.0 } else { 12.0 }))
                        .when(!is_last, |r| {
                            r.child(
                                div()
                                    .absolute()
                                    .left(px(7.0))
                                    .top(px(14.0))
                                    .bottom(px(0.0))
                                    .w(px(2.0))
                                    .bg(theme.teal),
                            )
                        })
                        .child(
                            div()
                                .size(px(16.0))
                                .flex_none()
                                .rounded_full()
                                .bg(theme.surface_0)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(div().size(px(10.0)).rounded_full().bg(theme.teal)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_size(px(12.0 * scale))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text)
                                        .child(commit.subject.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0 * scale))
                                        .text_color(theme.text_muted)
                                        .child(describe_result(commit)),
                                ),
                        ),
                );
            }
            result_list = result_list.child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(10.0))
                    .child(
                        div()
                            .size(px(16.0))
                            .flex_none()
                            .rounded_full()
                            .bg(theme.surface_0)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(div().size(px(10.0)).rounded_full().bg(theme.surface_hover)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(12.0 * scale))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text)
                                    .child(self.base_ref.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0 * scale))
                                    .text_color(theme.text_muted)
                                    .child(self.base_ref.clone()),
                            ),
                    ),
            );
            let result_pane = div()
                .flex_1()
                .min_w(px(0.0))
                .min_h_0()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .px(px(16.0))
                .py(px(10.0))
                .bg(theme.surface_0)
                .child(
                    div()
                        .pb(px(4.0))
                        .text_size(px(10.0 * scale))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme.text_muted)
                        .child("RESULT".to_string()),
                )
                .child(
                    div()
                        .id("rebase-result-list")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .child(result_list),
                );
            body = body.child(div().flex_1().min_h_0().flex().child(plan_pane).child(result_pane));
            if orphan_fold {
                body = body.child(
                    div()
                        .mt(px(8.0))
                        .px(px(12.0))
                        .py(px(8.0))
                        .rounded(px(8.0))
                        .bg(theme::tint(theme.red, 0.12))
                        .text_size(px(12.0 * scale))
                        .text_color(theme.red)
                        .child("A squash/fixup has no commit above it to fold into — git refuses such a plan.".to_string()),
                );
            }
        }

        let footer = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(15.0))
            .py(px(10.0))
            .border_t_1()
            .border_color(theme.line_soft)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(11.0 * scale))
                    .text_color(theme.text_muted)
                    .child("edit pauses to amend · conflicts pause the rebase in the Changes panel"),
            )
            .child(
                div()
                    .id("rebase-cancel")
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
                    .id("rebase-start")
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
                    .when(can_start, |b| {
                        b.cursor_pointer().hover(move |style| style.bg(theme.teal).border_color(theme.teal)).on_click(
                            cx.listener(move |view, _ev: &gpui::ClickEvent, _w, cx| {
                                if can_start {
                                    view.start(cx);
                                }
                            }),
                        )
                    })
                    .when(!can_start, |b| b.opacity(0.4))
                    .child(if self.running { "Rebasing." } else { "Start rebase" }.to_string()),
            );

        let card = div()
            .id("rebase-card")
            .w(px(card_w))
            .h(px(card_h))
            .flex()
            .flex_col()
            .overflow_hidden()
            .border_1()
            .border_color(theme.line_soft)
            .shadow(vec![gpui::BoxShadow::new(px(0.0), px(18.0), theme.shadow).blur_radius(px(50.0))])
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
            .id("rebase-overlay")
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
