//! Network + remote-config channels — the mirror of the network half of `ipc/remotes.ts` / `ipc/branches.ts`.

use tauri::AppHandle;

use super::{Args, IpcResult, ok};
use crate::auth::auth_git_env;
use crate::git::remotes;
use crate::settings;
use crate::state::AppState;

const CHANNELS: &[&str] = &[
    "remote:fetch",
    "remote:push",
    "remote:pull",
    "remote:listFull",
    "remote:addNew",
    "remote:setUrl",
    "remote:testUrl",
    "branch:push",
    "branch:pull",
    "branch:remoteDelete",
    "tag:pushOne",
    "tag:remoteList",
    "tag:remoteDelete",
];

pub async fn handle(_app: &AppHandle, state: &AppState, channel: &str, args: &Args) -> Option<IpcResult> {
    if !CHANNELS.contains(&channel) {
        return None;
    }
    let auth = auth_git_env(&settings::data_dir());
    // Not repo-gated: the URL test runs before any repository is involved.
    if channel == "remote:testUrl" {
        return Some(ok(remotes::test_remote_url(&args.str(0), &auth).await));
    }
    let repo = match state.repos.active() {
        Ok(r) => r,
        Err(e) => return Some(Err(e)),
    };
    Some(match channel {
        "remote:fetch" => remotes::fetch_all(&repo, &auth).await.and_then(ok),
        "remote:push" => match state.repos.resolve(args.dir(1).as_deref()) {
            Ok(dir) => remotes::push(&dir, args.flag(0), &auth).await.and_then(ok),
            Err(e) => Err(e),
        },
        "remote:pull" => remotes::pull(&repo, args.flag(0), &auth).await.and_then(ok),
        "remote:listFull" => remotes::list_remotes(&repo).await.and_then(ok),
        "remote:addNew" => {
            let r = remotes::add_remote(&repo, &args.str(0), &args.str(1)).await;
            state.ref_caches.forget_remote(&repo);
            r.and_then(ok)
        }
        "remote:setUrl" => {
            let r = remotes::set_remote_url(&repo, &args.str(0), &args.str(1)).await;
            state.ref_caches.forget_remote(&repo);
            r.and_then(ok)
        }
        "branch:push" => remotes::push_branch(&repo, &args.str(0), args.flag(1), &auth).await.and_then(ok),
        "branch:pull" => remotes::pull_branch(&repo, &args.str(0), &auth).await.and_then(ok),
        "branch:remoteDelete" => remotes::delete_remote_branch(&repo, &args.str(0), &auth).await.and_then(ok),
        "tag:pushOne" => remotes::push_tag(&repo, &args.str(0), &auth).await.and_then(ok),
        "tag:remoteList" => ok(remotes::remote_tags(&repo, &auth).await),
        "tag:remoteDelete" => remotes::delete_remote_tag(&repo, &args.str(0), &auth).await.and_then(ok),
        _ => unreachable!(),
    })
}
