//! History slice — the mirror of `src/main/ipc/history.ts` (graph log + commit body so far).

use super::{Args, IpcResult, ok};
use crate::git::log;
use crate::state::AppState;

const DEFAULT_LIMIT: usize = 500;

pub async fn handle(state: &AppState, channel: &str, args: &Args) -> Option<IpcResult> {
    let num = |i: usize, default: usize| args.opt::<f64>(i).ok().flatten().map(|n| n.max(0.0) as usize).unwrap_or(default);
    // Every channel here is repo-scoped (`handleRepo`): fail before running anything when no repo is open.
    let repo = || state.repos.active();
    Some(match channel {
        "repo:log" => match repo() {
            Ok(dir) => log::get_log(&dir, num(0, DEFAULT_LIMIT), &state.log_cache).await.and_then(ok),
            Err(e) => Err(e),
        },
        "repo:logCached" => repo().and_then(|dir| ok(state.log_cache.get(&dir, num(0, DEFAULT_LIMIT)))),
        "repo:logPage" => match repo() {
            Ok(dir) => log::get_log_page(&dir, num(0, 0), num(1, DEFAULT_LIMIT)).await.and_then(ok),
            Err(e) => Err(e),
        },
        "repo:logSolo" | "repo:logSoloPage" => match repo() {
            Ok(dir) => {
                let branch = args.opt::<String>(0).ok().flatten().unwrap_or_default();
                let (offset, limit) = if channel == "repo:logSolo" {
                    (0, num(1, DEFAULT_LIMIT))
                } else {
                    (num(1, 0), num(2, DEFAULT_LIMIT))
                };
                log::get_solo_log(&dir, &branch, offset, limit).await.and_then(ok)
            }
            Err(e) => Err(e),
        },
        "commit:body" => match repo() {
            Ok(active) => {
                let hash: String = args.opt(0).ok().flatten().unwrap_or_default();
                let pinned = args.opt::<String>(1).ok().flatten().filter(|d| !d.is_empty());
                match state.repos.resolve(pinned.as_deref().or(Some(&active))) {
                    Ok(dir) => ok(log::get_commit_body(&dir, &hash).await),
                    Err(e) => Err(e),
                }
            }
            Err(e) => Err(e),
        },
        _ => return None,
    })
}
