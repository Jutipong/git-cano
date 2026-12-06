//! Working-tree channels — the ported part of `src/main/ipc/changes.ts`.

use super::{Args, IpcResult, ok};
use crate::git::changes::{self, DiscardEntry};
use crate::state::AppState;

const CHANNELS: &[&str] = &[
    "file:diff",
    "file:diffMeta",
    "file:content",
    "file:image",
    "file:stage",
    "file:stageAll",
    "file:unstage",
    "file:unstageAll",
    "file:discard",
    "file:discardUnstaged",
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
        "file:diff" => ok(changes::diff(repo, &args.str(0), args.flag(1), args.num(2), args.flag(3)).await),
        "file:diffMeta" => ok(changes::diff_meta(repo, &args.str(0), args.flag(1)).await),
        "file:content" => ok(changes::file_content(repo, &args.str(0), args.flag(1)).await),
        "file:image" => ok(changes::image_version(repo, &args.str(0), &args.str(1)).await),
        "file:stage" => match args.req::<Vec<String>>(0) {
            Ok(paths) => changes::stage(repo, &paths).await.and_then(ok),
            Err(e) => Err(e),
        },
        "file:stageAll" => match state.repos.resolve(args.dir(0).as_deref()) {
            Ok(dir) => changes::stage_all(&dir).await.and_then(ok),
            Err(e) => Err(e),
        },
        "file:unstage" => match args.req::<Vec<String>>(0) {
            Ok(paths) => changes::unstage(repo, &paths).await.and_then(ok),
            Err(e) => Err(e),
        },
        "file:unstageAll" => changes::unstage_all(repo).await.and_then(ok),
        "file:discard" => match args.req::<Vec<DiscardEntry>>(0) {
            Ok(entries) => changes::discard(repo, &entries).await.and_then(ok),
            Err(e) => Err(e),
        },
        "file:discardUnstaged" => changes::discard_unstaged(repo).await.and_then(ok),
        _ => unreachable!(),
    })
}
