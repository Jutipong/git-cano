//! Local branch / stash / tag mutations — the mirror of the local half of `branches.ts`, `stash.ts` and `tags.ts`.
//! (Network operations — push/pull/fetch/remote deletes — need the auth env and are ported with the remotes slice.)

use std::path::Path;
use std::time::Instant;

use serde::Serialize;

use super::commits::{UndoJournal, UndoKind};
use super::refs::list_stashes;
use super::runner::git;
use super::status::parse_status;

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StashReapplyResult {
    pub stash_kept: bool,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct StashApplyResult {
    pub conflicted: bool,
}

const KEPT: StashReapplyResult = StashReapplyResult { stash_kept: true };
const CLEAN: StashReapplyResult = StashReapplyResult { stash_kept: false };

async fn run(repo: &str, args: &[&str]) -> Result<String, String> {
    git(Path::new(repo), args).await
}

async fn stash_tip(repo: &str) -> Option<String> {
    run(repo, &["rev-parse", "--verify", "--quiet", "refs/stash"])
        .await
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

async fn discard_all(repo: &str) -> Result<(), String> {
    run(repo, &["reset", "--hard"]).await?;
    run(repo, &["clean", "-f", "-d"]).await.map(|_| ())
}

async fn create_branch(
    repo: &str,
    name: &str,
    checkout: bool,
    start: Option<&str>,
) -> Result<(), String> {
    let start = start.filter(|s| !s.is_empty()).unwrap_or("HEAD");
    if checkout {
        run(repo, &["checkout", "-b", name, start]).await
    } else {
        run(repo, &["branch", name, start]).await
    }
    .map(|_| ())
}

/// True when `start`'s tree equals HEAD's — `checkout -b` then only moves the ref and local changes stay put.
async fn starts_at_head_tree(repo: &str, start: Option<&str>) -> bool {
    let start = start.filter(|s| !s.is_empty()).unwrap_or("HEAD");
    matches!(run(repo, &["diff", "--name-only", start, "HEAD"]).await, Ok(out) if out.trim().is_empty())
}

/// Stash local changes, run `action`, reapply. The stash tip — not the exit code — decides whether the reapply worked
/// (`withStashedChanges`).
async fn with_stashed_changes<F, Fut>(
    repo: &str,
    message: &str,
    action: F,
) -> Result<StashReapplyResult, String>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<(), String>>,
{
    let started = Instant::now();
    let status = parse_status(&run(repo, &["status", "--porcelain", "-b", "-u", "--null"]).await?);
    log::debug!(target: "git", "{message}: status {}ms ({} files)", started.elapsed().as_millis(), status.files.len());
    if status.files.is_empty() {
        action().await?;
        return Ok(CLEAN);
    }
    let include_untracked = status.files.iter().any(|(_, _, working)| *working == '?');
    let mut push = vec!["stash", "push"];
    if include_untracked {
        push.push("--include-untracked");
    }
    push.extend(["-m", message]);
    run(repo, &push).await?;
    let created = stash_tip(repo).await;
    if let Err(error) = action().await {
        let _ = run(repo, &["stash", "pop"]).await;
        if created.is_some() && stash_tip(repo).await == created {
            log::warn!(target: "git", "{message}: checkout failed and the stash could not be restored — keeping the stash entry");
        }
        return Err(error);
    }
    match run(repo, &["stash", "pop"]).await {
        Ok(_) if created.is_some() && stash_tip(repo).await == created => {
            log::warn!(target: "git", "{message}: stash could not be reapplied cleanly — keeping the stash entry");
            Ok(KEPT)
        }
        Ok(_) => Ok(CLEAN),
        Err(_) => Ok(KEPT),
    }
}

pub async fn create_branch_with_options(
    repo: &str,
    name: &str,
    checkout: bool,
    local_changes: &str,
    start: Option<&str>,
) -> Result<StashReapplyResult, String> {
    if !checkout || local_changes == "keep" {
        create_branch(repo, name, checkout, start).await?;
        return Ok(CLEAN);
    }
    if local_changes == "discard" {
        discard_all(repo).await?;
        create_branch(repo, name, true, start).await?;
        return Ok(CLEAN);
    }
    if starts_at_head_tree(repo, start).await {
        create_branch(repo, name, true, start).await?;
        return Ok(CLEAN);
    }
    with_stashed_changes(repo, &format!("create-branch: {name}"), || {
        create_branch(repo, name, true, start)
    })
    .await
}

pub async fn checkout_with_options(
    repo: &str,
    reference: &str,
    local_changes: &str,
) -> Result<StashReapplyResult, String> {
    let checkout = || async { run(repo, &["checkout", reference]).await.map(|_| ()) };
    match local_changes {
        "keep" => checkout().await.map(|_| CLEAN),
        "discard" => {
            discard_all(repo).await?;
            checkout().await.map(|_| CLEAN)
        }
        _ => with_stashed_changes(repo, &format!("switch-branch: {reference}"), checkout).await,
    }
}

pub async fn checkout_remote_with_options(
    repo: &str,
    reference: &str,
    local_changes: &str,
) -> Result<StashReapplyResult, String> {
    let trimmed = reference.strip_prefix("remotes/").unwrap_or(reference);
    let (remote, branch) = trimmed.split_once('/').unwrap_or((trimmed, ""));
    if remote.is_empty() || branch.is_empty() {
        return Err(format!("Invalid remote branch reference: {reference}"));
    }
    let target = format!("{remote}/{branch}");
    let local_exists = run(
        repo,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ],
    )
    .await
    .is_ok();
    let do_checkout = || async {
        if local_exists {
            run(repo, &["checkout", branch]).await?;
            let upstream = run(
                repo,
                &[
                    "rev-parse",
                    "--abbrev-ref",
                    &format!("{branch}@{{upstream}}"),
                ],
            )
            .await
            .ok()
            .map(|s| s.trim().to_string());
            if upstream.as_deref() != Some(target.as_str()) {
                run(repo, &["branch", "--set-upstream-to", &target, branch]).await?;
            }
        } else {
            run(repo, &["checkout", "-b", branch, "--track", &target]).await?;
        }
        Ok(())
    };
    match local_changes {
        "keep" => do_checkout().await.map(|_| CLEAN),
        "discard" => {
            discard_all(repo).await?;
            do_checkout().await.map(|_| CLEAN)
        }
        _ => with_stashed_changes(repo, &format!("switch-branch: {branch}"), do_checkout).await,
    }
}

pub async fn delete_branch(repo: &str, name: &str) -> Result<(), String> {
    run(repo, &["branch", "-D", name]).await.map(|_| ())
}

/// Files touched by the commits visible in branch Solo (`listSoloFiles`).
pub async fn solo_files(repo: &str, branch: &str, limit: u32) -> Result<Vec<String>, String> {
    let rev = branch.trim();
    if rev.is_empty() || rev.contains(['\0', '\r', '\n']) {
        return Err("A branch is required".into());
    }
    run(repo, &["rev-parse", "--verify", rev]).await?;
    let text = run(
        repo,
        &[
            "log",
            "--pretty=format:",
            "--name-only",
            &format!("--max-count={limit}"),
            rev,
            "--",
        ],
    )
    .await?;
    let mut seen = std::collections::HashSet::new();
    Ok(text
        .split('\n')
        .map(str::trim)
        .filter(|l| !l.is_empty() && seen.insert(l.to_string()))
        .map(String::from)
        .collect())
}

// ---- stash ----

pub async fn create_stash(repo: &str, message: &str) -> Result<(), String> {
    let message = if message.is_empty() { "WIP" } else { message };
    run(
        repo,
        &["stash", "push", "--include-untracked", "-m", message],
    )
    .await
    .map(|_| ())
}

pub async fn apply_stash(repo: &str, index: u32, pop: bool) -> Result<StashApplyResult, String> {
    run(
        repo,
        &[
            "stash",
            if pop { "pop" } else { "apply" },
            &format!("stash@{{{index}}}"),
        ],
    )
    .await?;
    // A conflicted apply reports on stdout with an empty stderr — ask the index for unmerged paths instead.
    let unmerged = run(repo, &["diff", "--name-only", "--diff-filter=U"])
        .await
        .unwrap_or_default();
    Ok(StashApplyResult {
        conflicted: !unmerged.trim().is_empty(),
    })
}

pub async fn drop_stash(repo: &str, index: u32, journal: &UndoJournal) -> Result<(), String> {
    let doomed = list_stashes(repo)
        .await
        .ok()
        .and_then(|list| list.into_iter().find(|s| s.index == index));
    run(repo, &["stash", "drop", &format!("stash@{{{index}}}")]).await?;
    if let Some(entry) = doomed {
        journal.push(
            repo,
            "stash delete",
            "Stash restored",
            UndoKind::DropStash {
                hash: entry.hash,
                message: entry.message,
            },
        );
    }
    Ok(())
}

// ---- tags ----

pub async fn create_tag(
    repo: &str,
    name: &str,
    hash: Option<&str>,
    message: Option<&str>,
) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Tag name is required".into());
    }
    let mut args = vec!["tag"];
    let message = message.map(str::trim).filter(|m| !m.is_empty());
    match message {
        Some(m) => args.extend(["-a", name, "-m", m]),
        None => args.push(name),
    }
    if let Some(h) = hash.filter(|h| !h.is_empty()) {
        args.push(h);
    }
    run(repo, &args).await.map(|_| ())
}

pub async fn delete_tag(repo: &str, name: &str) -> Result<(), String> {
    run(repo, &["tag", "-d", name]).await.map(|_| ())
}
