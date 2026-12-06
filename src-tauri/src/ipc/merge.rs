//! Merge / conflict / cherry-pick / reset / squash / rebase channels — the mirror of `ipc/conflicts.ts`, `ipc/rebase.ts` and the
//! merge/reset channels of `ipc/branches.ts`.

use super::{Args, IpcResult, ok};
use crate::git::merge::{self, RebaseEntry};
use crate::state::AppState;

const CHANNELS: &[&str] = &[
    "branch:mergeCheck",
    "branch:mergeInto",
    "merge:continue",
    "merge:abort",
    "conflict:side",
    "conflict:read",
    "conflict:versions",
    "conflict:save",
    "conflict:resolved",
    "commit:cherryPick",
    "commit:cherryPickCheck",
    "cherryPick:continue",
    "cherryPick:abort",
    "ref:reset",
    "squash:plan",
    "squash:run",
    "rebase:plan",
    "rebase:start",
    "rebase:continue",
    "rebase:abort",
];

pub async fn handle(state: &AppState, channel: &str, args: &Args) -> Option<IpcResult> {
    if !CHANNELS.contains(&channel) {
        return None;
    }
    let active = match state.repos.active() {
        Ok(r) => r,
        Err(e) => return Some(Err(e)),
    };
    let repo = active.as_str();
    Some(match channel {
        "branch:mergeCheck" => merge::merge_check(repo, &args.str(0), &args.str(1)).await.and_then(ok),
        "branch:mergeInto" => {
            let mode = args.dir(2).unwrap_or_else(|| "default".into());
            merge::merge_into(repo, &args.str(0), &args.str(1), &mode, &state.undo)
                .await
                .and_then(ok)
        }
        "merge:continue" => merge::continue_merge(repo).await.and_then(ok),
        "merge:abort" => merge::abort_merge(repo).await.and_then(ok),
        "conflict:side" => merge::checkout_side(repo, &args.str(0), &args.str(1)).await.and_then(ok),
        "conflict:read" => ok(merge::read_conflict_file(repo, &args.str(0))),
        "conflict:versions" => ok(merge::conflict_versions(repo, &args.str(0)).await),
        "conflict:save" => merge::save_resolved_file(repo, &args.str(0), &args.str(1)).await.and_then(ok),
        "conflict:resolved" => match args.req::<Vec<String>>(0) {
            Ok(files) => merge::mark_resolved(repo, &files).await.and_then(ok),
            Err(e) => Err(e),
        },
        "commit:cherryPick" => merge::cherry_pick(repo, &args.str(0), &state.undo).await.and_then(ok),
        "commit:cherryPickCheck" => merge::cherry_pick_check(repo, &args.str(0), &args.str(1)).await.and_then(ok),
        "cherryPick:continue" => merge::cherry_pick_continue(repo).await.and_then(ok),
        "cherryPick:abort" => merge::cherry_pick_abort(repo).await.and_then(ok),
        "ref:reset" => merge::reset_to(repo, &args.str(0), &args.str(1), &state.undo).await.and_then(ok),
        "squash:plan" => merge::squash_plan(repo, &args.str(0)).await.and_then(ok),
        "squash:run" => merge::squash_commits(repo, &args.str(0), &args.str(1), &state.undo)
            .await
            .and_then(ok),
        // The rebase modal can outlive a tab switch, so plan/start are pinned to the repo it was opened for.
        "rebase:plan" => match state.repos.resolve(args.dir(1).as_deref()) {
            Ok(dir) => merge::rebase_plan(&dir, &args.str(0)).await.and_then(ok),
            Err(e) => Err(e),
        },
        "rebase:start" => match (state.repos.resolve(args.dir(2).as_deref()), args.req::<Vec<RebaseEntry>>(1)) {
            (Ok(dir), Ok(entries)) => merge::start_interactive_rebase(&dir, &args.str(0), &entries, &state.rebases, &state.undo)
                .await
                .and_then(ok),
            (Err(e), _) | (_, Err(e)) => Err(e),
        },
        "rebase:continue" => merge::rebase_continue(repo, &state.rebases, &state.undo).await.and_then(ok),
        "rebase:abort" => merge::rebase_abort(repo, &state.rebases).await.and_then(ok),
        _ => unreachable!(),
    })
}
