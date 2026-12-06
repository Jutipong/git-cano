//! Branch / tag / stash channels, remote presence and `repo:state` (local half of `ipc/branches.ts`, `ipc/remotes.ts`, `ipc/stash.ts`,
//! `ipc/conflicts.ts`).

use super::{Args, IpcResult, ok};
use crate::git::{branches, refs};
use crate::state::AppState;

const CHANNELS: &[&str] = &[
    "branch:list",
    "branch:cached",
    "branch:soloFiles",
    "branch:create",
    "branch:checkout",
    "branch:checkoutRemote",
    "branch:delete",
    "tag:list",
    "tag:create",
    "tag:delete",
    "stash:list",
    "stash:create",
    "stash:apply",
    "stash:drop",
    "remote:has",
    "repo:state",
];

pub async fn handle(state: &AppState, channel: &str, args: &Args) -> Option<IpcResult> {
    if !CHANNELS.contains(&channel) {
        return None;
    }
    // `localChanges || 'keep'`
    let mode = |i: usize| args.dir(i).unwrap_or_else(|| "keep".into());
    let repo = match state.repos.active() {
        Ok(r) => r,
        Err(e) => return Some(Err(e)),
    };
    Some(match channel {
        "branch:list" => refs::list_branches(&repo, &state.ref_caches).await.and_then(ok),
        "branch:cached" => ok(state.ref_caches.cached_branches(&repo)),
        "tag:list" => refs::list_tags(&repo).await.and_then(ok),
        "stash:list" => refs::list_stashes(&repo).await.and_then(ok),
        "remote:has" => refs::has_remote(&repo, &state.ref_caches).await.and_then(ok),
        "repo:state" => ok(refs::repo_state(&repo)),
        "branch:soloFiles" => branches::solo_files(&repo, &args.str(0), args.num(1).unwrap_or(500))
            .await
            .and_then(ok),
        "branch:create" => {
            let start = args.dir(2);
            branches::create_branch_with_options(&repo, &args.str(0), args.flag(1), &mode(3), start.as_deref())
                .await
                .and_then(ok)
        }
        "branch:checkout" => branches::checkout_with_options(&repo, &args.str(0), &mode(1)).await.and_then(ok),
        "branch:checkoutRemote" => branches::checkout_remote_with_options(&repo, &args.str(0), &mode(1))
            .await
            .and_then(ok),
        "branch:delete" => branches::delete_branch(&repo, &args.str(0)).await.and_then(ok),
        "tag:create" => {
            let (hash, message) = (args.dir(1), args.dir(2));
            branches::create_tag(&repo, &args.str(0), hash.as_deref(), message.as_deref())
                .await
                .and_then(ok)
        }
        "tag:delete" => branches::delete_tag(&repo, &args.str(0)).await.and_then(ok),
        "stash:create" => branches::create_stash(&repo, &args.str(0)).await.and_then(ok),
        "stash:apply" => branches::apply_stash(&repo, args.num(0).unwrap_or(0), args.flag(1))
            .await
            .and_then(ok),
        "stash:drop" => branches::drop_stash(&repo, args.num(0).unwrap_or(0), &state.undo)
            .await
            .and_then(ok),
        _ => unreachable!(),
    })
}
