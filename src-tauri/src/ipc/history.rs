//! History slice — the mirror of `src/main/ipc/history.ts`.

use std::path::Path;

use super::{Args, IpcResult, ok};
use crate::git::commits::UndoKind;
use crate::git::runner::git;
use crate::git::status::parse_status;
use crate::git::{commits, log};
use crate::state::AppState;

const DEFAULT_LIMIT: usize = 500;
const CHANNELS: &[&str] = &[
    "repo:log",
    "repo:logCached",
    "repo:logPage",
    "repo:logSolo",
    "repo:logSoloPage",
    "commit:body",
    "reflog:list",
    "reflog:restore",
    "file:history",
    "file:blame",
];

/// `restoreReflog`: moves the current branch back to a reflog entry; journaled so the restore itself is undoable.
async fn restore_reflog(repo: &str, target: &str, journal: &commits::UndoJournal) -> Result<String, String> {
    let target = target.trim();
    if target.is_empty() {
        return Err("A reflog entry is required".into());
    }
    let dir = Path::new(repo);
    git(dir, &["rev-parse", "--verify", &format!("{target}^{{commit}}")]).await?;
    if !parse_status(&git(dir, &["status", "--porcelain", "-b", "-u", "--null"]).await?)
        .files
        .is_empty()
    {
        return Err("Commit or stash your changes first".into());
    }
    let head_before = git(dir, &["rev-parse", "HEAD"]).await?.trim().to_string();
    git(dir, &["reset", "--hard", target]).await?;
    journal.push(
        repo,
        "reflog restore",
        "Reflog restore undone",
        UndoKind::Reset { head_before, mode: "hard" },
    );
    Ok(git(dir, &["rev-parse", "HEAD"]).await?.trim().to_string())
}

pub async fn handle(state: &AppState, channel: &str, args: &Args) -> Option<IpcResult> {
    if !CHANNELS.contains(&channel) {
        return None;
    }
    // Every channel here is repo-scoped (`handleRepo`): fail before running anything when no repo is open.
    let dir = match state.repos.active() {
        Ok(d) => d,
        Err(e) => return Some(Err(e)),
    };
    let num = |i: usize, default: usize| args.num(i).map(|n| n as usize).unwrap_or(default);
    Some(match channel {
        "repo:log" => log::get_log(&dir, num(0, DEFAULT_LIMIT), &state.log_cache).await.and_then(ok),
        "repo:logCached" => ok(state.log_cache.get(&dir, num(0, DEFAULT_LIMIT))),
        "repo:logPage" => log::get_log_page(&dir, num(0, 0), num(1, DEFAULT_LIMIT)).await.and_then(ok),
        "repo:logSolo" => log::get_solo_log(&dir, &args.str(0), 0, num(1, DEFAULT_LIMIT)).await.and_then(ok),
        "repo:logSoloPage" => log::get_solo_log(&dir, &args.str(0), num(1, 0), num(2, DEFAULT_LIMIT))
            .await
            .and_then(ok),
        "commit:body" => match state.repos.resolve(args.dir(1).as_deref()) {
            Ok(pinned) => ok(log::get_commit_body(&pinned, &args.str(0)).await),
            Err(e) => Err(e),
        },
        "reflog:list" => ok(log::list_reflog(&dir, args.num(0)).await),
        "reflog:restore" => restore_reflog(&dir, &args.str(0), &state.undo).await.and_then(ok),
        "file:history" => log::file_history(&dir, &args.str(0)).await.and_then(ok),
        "file:blame" => {
            let rev = args.dir(1).map(|r| r.trim().to_string()).filter(|r| !r.is_empty());
            log::blame(&dir, &args.str(0), rev.as_deref()).await.and_then(ok)
        }
        _ => unreachable!(),
    })
}
