//! Commit browsing + commit actions — the ported part of `ipc/history.ts` (`commit:details`), `ipc/changes.ts` (commit file views)
//! and `ipc/commits.ts`.

use super::{Args, IpcResult, ok};
use crate::git::commits;
use crate::state::AppState;

const CHANNELS: &[&str] = &[
    "commit:details",
    "file:commitDiff",
    "file:commitDiffWithMeta",
    "file:diffWorktree",
    "file:commitImage",
    "file:commitContent",
    "commit:message",
    "commit:revert",
    "commit:checkout",
    "git:undoPeek",
    "git:undo",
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
        "commit:details" => commits::commit_details(repo, &args.str(0)).await.and_then(ok),
        "file:commitDiffWithMeta" => {
            ok(commits::commit_file_diff_with_meta(repo, &args.str(0), &args.str(1), args.num(2), args.flag(3)).await)
        }
        "file:commitDiff" => ok(
            commits::commit_file_diff_with_meta(repo, &args.str(0), &args.str(1), args.num(2), args.flag(3))
                .await
                .lines,
        ),
        "file:diffWorktree" => commits::diff_to_worktree(repo, &args.str(0), &args.str(1)).await.and_then(ok),
        "file:commitImage" => ok(commits::commit_image(repo, &args.str(0), &args.str(1)).await),
        "file:commitContent" => ok(commits::commit_file_content(repo, &args.str(0), &args.str(1)).await),
        "commit:message" => match state.repos.resolve(args.dir(2).as_deref()) {
            Ok(dir) => commits::commit_message(&dir, &args.str(0), args.flag(1), &state.undo)
                .await
                .and_then(ok),
            Err(e) => Err(e),
        },
        "commit:revert" => commits::revert_commit(repo, &args.str(0), &state.undo).await.and_then(ok),
        "commit:checkout" => commits::checkout_commit(repo, &args.str(0)).await.and_then(ok),
        "git:undoPeek" => ok(state
            .repos
            .resolve(args.dir(0).as_deref())
            .ok()
            .and_then(|dir| state.undo.peek(&dir))),
        "git:undo" => match (state.repos.resolve(args.dir(1).as_deref()), args.opt::<f64>(0)) {
            (Ok(dir), Ok(Some(id))) => state.undo.undo(&dir, id as u64).await.and_then(ok),
            // Like `undoStackFor()`: an unresolvable repo just means there is nothing to undo.
            _ => Err("Nothing to undo — the action expired".into()),
        },
        _ => unreachable!(),
    })
}
