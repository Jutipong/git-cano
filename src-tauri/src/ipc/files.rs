//! Stash file views, file lists / ignore rules, hunk staging and markdown images (rest of `ipc/stash.ts` and `ipc/changes.ts`).

use super::{Args, IpcResult, ok};
use crate::git::files;
use crate::state::AppState;

const CHANNELS: &[&str] = &[
    "stash:files",
    "stash:fileDiff",
    "stash:fileMeta",
    "stash:imageVersion",
    "stash:fileContent",
    "file:list",
    "file:listIgnored",
    "file:listIgnoredFolder",
    "file:ignoreSource",
    "file:addIgnoreRule",
    "patch:raw",
    "patch:stageHunks",
    "markdown:image",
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
    // Ignore-rule channels take an optional repo-pinned `dir` as their last argument.
    let pinned = |i: usize| state.repos.resolve(args.dir(i).as_deref());
    Some(match channel {
        "stash:files" => files::stash_files(repo, &args.str(0)).await.and_then(ok),
        "stash:fileDiff" => ok(files::stash_file_diff(repo, &args.str(0), &args.str(1), args.num(2), args.flag(3)).await),
        "stash:fileMeta" => ok(files::stash_file_meta(repo, &args.str(0), &args.str(1)).await),
        "stash:imageVersion" => ok(files::stash_image(repo, &args.str(0), &args.str(1)).await),
        "stash:fileContent" => ok(files::stash_file_content(repo, &args.str(0), &args.str(1)).await),
        "file:list" => {
            let commit = args.dir(0).filter(|h| !h.trim().is_empty());
            files::list_files(repo, commit.as_deref()).await.and_then(ok)
        }
        "file:listIgnored" => match pinned(0) {
            Ok(dir) => files::list_ignored(&dir).await.and_then(ok),
            Err(e) => Err(e),
        },
        "file:listIgnoredFolder" => pinned(1)
            .and_then(|dir| files::list_ignored_folder(&dir, &args.str(0)))
            .and_then(ok),
        "file:ignoreSource" => match pinned(1) {
            Ok(dir) => files::ignore_source(&dir, &args.str(0)).await.and_then(ok),
            Err(e) => Err(e),
        },
        "file:addIgnoreRule" => match pinned(1) {
            Ok(dir) => files::add_ignore_rule(&dir, &args.str(0)).await.and_then(ok),
            Err(e) => Err(e),
        },
        "patch:raw" => ok(files::raw_patch(repo, &args.str(0), args.flag(1)).await),
        "patch:stageHunks" => match args.req::<Vec<i64>>(2) {
            Ok(hunks) => files::stage_hunks(repo, &args.str(0), args.flag(1), &hunks, args.flag(3))
                .await
                .and_then(ok),
            Err(e) => Err(e),
        },
        "markdown:image" => {
            let (commit, stash) = (args.dir(2), args.dir(3));
            ok(files::markdown_image(repo, &args.str(0), &args.str(1), commit.as_deref(), stash.as_deref()).await)
        }
        _ => unreachable!(),
    })
}
