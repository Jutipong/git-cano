//! Shared git-operation flows for the Phase 5 menus and sync actions: busy-gated core runs
//! with the Vue toast/undo conventions (`run()`/`runGitFlow()`/`notifyUndoable` in App.vue),
//! the merge/cherry-pick pre-flight checks that end in a confirm, and the checkout
//! local-changes decision (`resolveCheckoutMode` folded into one confirm).

use std::future::Future;

use gpui::{Context, Entity};

use crate::runtime;
use crate::state::feedback::{ConfirmAction, Feedback, ToastKind};
use crate::state::repo::RepoStore;
use crate::state::ui::UiSettings;
use crate::views::graph::GraphView;

pub const STASH_KEPT_MESSAGE: &str =
    "Local changes could not be reapplied cleanly - the stash entry is still saved";

#[derive(Clone)]
pub struct OpDeps {
    pub feedback: Entity<Feedback>,
    pub repos: Entity<RepoStore>,
    pub graph: Entity<GraphView>,
}

impl OpDeps {
    pub fn is_busy(&self, cx: &gpui::App) -> bool {
        self.feedback.read(cx).busy
    }
}

/// Runs one git operation on the core behind the busy gate. The future resolves to
/// `Ok(stash_kept)`; success refreshes the repo status (and log when active) and toasts
/// `done` — undoable ops pin the journal entry they just pushed (`Undo` toast).
pub fn run_git_op<V: 'static>(
    cx: &mut Context<V>,
    deps: &OpDeps,
    repo: String,
    done: String,
    kind: ToastKind,
    undoable: bool,
    fut: impl Future<Output = Result<bool, String>> + Send + 'static,
) {
    deps.feedback.update(cx, |feedback, _| feedback.busy = true);
    let core = deps.repos.read(cx).core.clone();
    let feedback = deps.feedback.clone();
    let repos = deps.repos.clone();
    let graph = deps.graph.clone();
    let task_repo = repo.clone();
    let rx = runtime::core_task(async move {
        let kept = fut.await?;
        let status = cano_core::git::status::status_for(&task_repo).await.ok();
        Ok::<_, String>((kept, status))
    });
    cx.spawn(async move |this, cx| {
        let result = rx.await;
        let _ = this.update(cx, |_, cx| {
            feedback.update(cx, |feedback, cx| {
                feedback.busy = false;
                match &result {
                    Ok(Ok((kept, _))) => {
                        if *kept {
                            feedback.notify(STASH_KEPT_MESSAGE, Some(ToastKind::Warning));
                        } else if undoable {
                            let toast_id = feedback.notify_undoable(done.clone(), kind);
                            if let Some(preview) = core.undo.peek(&repo) {
                                feedback.register_undo(toast_id, repo.clone(), preview.id);
                            }
                        } else {
                            feedback.notify(done.clone(), Some(kind));
                        }
                    }
                    Ok(Err(e)) => feedback.notify_error(e.clone()),
                    Err(_) => {}
                }
                cx.notify();
            });
            if let Ok(Ok((_, Some(status)))) = &result {
                let is_active = repos.read(cx).active_path().as_deref() == Some(repo.as_str());
                repos.update(cx, |repos, _| repos.apply_status(status.clone()));
                if is_active {
                    graph.update(cx, |graph, cx| graph.refresh_log(cx));
                }
            }
            cx.notify();
        });
    })
    .detach();
}

fn file_count(n: usize) -> String {
    format!("{n} file{}", if n == 1 { "" } else { "s" })
}

/// The dirty-worktree guard shared by merge and cherry-pick: a blocking confirm whose
/// action is creating a stash (Vue `ensureCleanWorktree` + `showUncommittedChanges`).
fn ask_dirty_confirm<V: 'static>(cx: &mut Context<V>, deps: &OpDeps, repo: &str, dirty: usize) {
    deps.feedback.update(cx, |feedback, _| {
        feedback.ask_confirm(
            format!(
                "{} uncommitted — stash or commit them first, then try again.",
                file_count(dirty)
            ),
            "Create stash",
            ConfirmAction::OpenStashPrompt {
                repo: repo.to_string(),
            },
        );
    });
    cx.notify();
}

/// Merge `source` into `target` with the pre-flight conflict check (App.vue `mergeBranchOnto`).
pub fn merge_flow<V: 'static>(
    cx: &mut Context<V>,
    deps: &OpDeps,
    repo: String,
    source: String,
    target: String,
) {
    if deps.is_busy(cx) {
        return;
    }
    deps.feedback.update(cx, |feedback, _| feedback.busy = true);
    let deps_owned = deps.clone();
    let feedback = deps.feedback.clone();
    let task_repo = repo.clone();
    let task_source = source.clone();
    let task_target = target.clone();
    let rx = runtime::core_task(async move {
        let status = cano_core::git::status::status_for(&task_repo).await?;
        if !status.files.is_empty() {
            return Ok::<_, String>(Preflight::Dirty(status.files.len()));
        }
        let check = cano_core::git::merge::merge_check(&task_repo, &task_source, &task_target)
            .await
            .unwrap_or(cano_core::git::merge::MergeCheck {
                supported: false,
                fast_forward: false,
                conflicts: vec![],
                commits: None,
            });
        Ok(Preflight::Ready(check))
    });
    cx.spawn(async move |this, cx| {
        let result = rx.await;
        let _ = this.update(cx, |_, cx| {
            feedback.update(cx, |feedback, _| feedback.busy = false);
            match result {
                Ok(Ok(Preflight::Dirty(dirty))) => ask_dirty_confirm(cx, &deps_owned, &repo, dirty),
                Ok(Ok(Preflight::Ready(check))) => {
                    let will_conflict = !check.conflicts.is_empty();
                    let (message, label) = if !check.supported {
                        (
                            format!("Conflict check unavailable — merge {source} into {target}?"),
                            "Merge".to_string(),
                        )
                    } else if will_conflict {
                        (
                            format!(
                                "{} conflict — will checkout \"{target}\" to resolve conflicts.",
                                file_count(check.conflicts.len())
                            ),
                            "Merge & resolve".to_string(),
                        )
                    } else if check.fast_forward {
                        (
                            format!("Fast-forward: {target} just moves up to {source}."),
                            "Merge".to_string(),
                        )
                    } else {
                        match check.commits {
                            Some(n) => (
                                format!("Merges cleanly — {n} commit{} from {source} into {target}.", if n == 1 { "" } else { "s" }),
                                "Merge".to_string(),
                            ),
                            None => (
                                format!("A merge commit is created on {target}."),
                                "Merge".to_string(),
                            ),
                        }
                    };
                    feedback.update(cx, |feedback, _| {
                        feedback.ask_confirm(
                            message,
                            &label,
                            ConfirmAction::MergeBranch {
                                repo: repo.clone(),
                                source: source.clone(),
                                target: target.clone(),
                            },
                        );
                    });
                    cx.notify();
                }
                Ok(Err(e)) => {
                    feedback.update(cx, |feedback, _| feedback.notify_error(e));
                    cx.notify();
                }
                Err(_) => {}
            }
        });
    })
    .detach();
}

/// Cherry-pick `hash` onto `target` with the same pre-flight shape (App.vue `cherryPickOnto`).
pub fn cherry_pick_flow<V: 'static>(
    cx: &mut Context<V>,
    deps: &OpDeps,
    repo: String,
    hash: String,
    target: String,
) {
    if deps.is_busy(cx) {
        return;
    }
    deps.feedback.update(cx, |feedback, _| feedback.busy = true);
    let deps_owned = deps.clone();
    let feedback = deps.feedback.clone();
    let short = hash.chars().take(7).collect::<String>();
    let task_repo = repo.clone();
    let task_hash = hash.clone();
    let task_target = target.clone();
    let rx = runtime::core_task(async move {
        let status = cano_core::git::status::status_for(&task_repo).await?;
        if !status.files.is_empty() {
            return Ok::<_, String>(Preflight::Dirty(status.files.len()));
        }
        let check = cano_core::git::merge::cherry_pick_check(&task_repo, &task_hash, &task_target)
            .await
            .unwrap_or(cano_core::git::merge::MergeCheck {
                supported: false,
                fast_forward: false,
                conflicts: vec![],
                commits: None,
            });
        Ok(Preflight::Ready(check))
    });
    cx.spawn(async move |this, cx| {
        let result = rx.await;
        let _ = this.update(cx, |_, cx| {
            feedback.update(cx, |feedback, _| feedback.busy = false);
            match result {
                Ok(Ok(Preflight::Dirty(dirty))) => ask_dirty_confirm(cx, &deps_owned, &repo, dirty),
                Ok(Ok(Preflight::Ready(check))) => {
                    let will_conflict = !check.conflicts.is_empty();
                    let (message, label) = if !check.supported {
                        (
                            format!("Conflict check unavailable — pick {short} onto {target}?"),
                            "Cherry-pick".to_string(),
                        )
                    } else if check.fast_forward {
                        (
                            format!("Already in {target} — the pick would come out empty. Pick {short} anyway?"),
                            "Cherry-pick".to_string(),
                        )
                    } else if will_conflict {
                        (
                            format!(
                                "{} conflict — will checkout \"{target}\" to resolve conflicts.",
                                file_count(check.conflicts.len())
                            ),
                            "Cherry-pick & resolve".to_string(),
                        )
                    } else {
                        (
                            format!("{short} is replayed as a new commit on {target}."),
                            "Cherry-pick".to_string(),
                        )
                    };
                    feedback.update(cx, |feedback, _| {
                        feedback.ask_confirm(
                            message,
                            &label,
                            ConfirmAction::CherryPickOnto {
                                repo: repo.clone(),
                                hash: hash.clone(),
                                target: target.clone(),
                                short: short.clone(),
                            },
                        );
                    });
                    cx.notify();
                }
                Ok(Err(e)) => {
                    feedback.update(cx, |feedback, _| feedback.notify_error(e));
                    cx.notify();
                }
                Err(_) => {}
            }
        });
    })
    .detach();
}

enum Preflight {
    Dirty(usize),
    Ready(cano_core::git::merge::MergeCheck),
}

/// Checkout with the local-changes decision folded into one confirm (Vue `SwitchDialog`
/// reduced to the persisted `ui.localChangesMode` choice, stated in the message).
pub fn checkout_flow<V: 'static>(
    cx: &mut Context<V>,
    deps: &OpDeps,
    ui: &Entity<UiSettings>,
    repo: String,
    reference: String,
    remote: bool,
    target: String,
) {
    if deps.is_busy(cx) {
        return;
    }
    let dirty = deps
        .repos
        .read(cx)
        .tabs
        .iter()
        .find(|t| t.path == repo)
        .and_then(|t| t.status.clone())
        .map(|s| !s.files.is_empty())
        .unwrap_or(false);
    if !dirty {
        let core = deps.repos.read(cx).core.clone();
        let done = format!("Checked out {target}");
        let task_repo = repo.clone();
        let task_ref = reference.clone();
        run_git_op(cx, deps, repo, done, ToastKind::Success, false, async move {
            let _ = core;
            if remote {
                cano_core::git::branches::checkout_remote_with_options(&task_repo, &task_ref, "keep")
                    .await
                    .map(|r| r.stash_kept)
            } else {
                cano_core::git::branches::checkout_with_options(&task_repo, &task_ref, "keep")
                    .await
                    .map(|r| r.stash_kept)
            }
        });
        return;
    }
    let mode = ui.read(cx).local_changes_mode.clone();
    let message = match mode.as_str() {
        "discard" => format!("Discard local changes and switch to {target}? This cannot be undone."),
        "keep" => format!("Switch to {target}, keeping local changes? Git may refuse if they conflict."),
        _ => format!("Stash local changes and switch to {target}?"),
    };
    deps.feedback.update(cx, |feedback, _| {
        feedback.ask_confirm(
            message,
            "Switch branch",
            ConfirmAction::CheckoutConfirmed {
                repo: repo.clone(),
                reference,
                remote,
                local_changes: mode,
                target,
            },
        );
    });
    cx.notify();
}

/// `origin/main` / `remotes/origin/main` → `main` (Sidebar.vue `localNameForRemote`).
pub fn local_name_for_remote(name: &str) -> String {
    let trimmed = name.strip_prefix("remotes/").unwrap_or(name);
    match trimmed.split_once('/') {
        Some((_, rest)) => rest.to_string(),
        None => trimmed.to_string(),
    }
}
