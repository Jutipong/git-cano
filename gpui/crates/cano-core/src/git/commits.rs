//! Commit browsing + commit actions — the mirror of `getCommitDetails` (history.ts), `commitContent.ts`, `commits.ts` and `undo.ts`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;

use super::diff::{
    CommitDetails, CommitFileDiff, DiffLine, DiffMeta, WholeFile, cap_diff_lines, commit_diff_meta,
    parse_commit_show, parse_diff,
};
use super::runner::{git, git_bytes};
use super::status::parse_status;
use super::util::{
    FileContent, GitImage, MAX_SNAPSHOT_BYTES, PREVIEW_MAX_BYTES, is_image, looks_binary, mime_for,
    raw_diff_text, read_blob_under, to_file_content, whole_file_lines,
};

pub async fn commit_details(repo: &str, hash: &str) -> Result<CommitDetails, String> {
    let output = git(
        Path::new(repo),
        &[
            "show",
            "-m",
            "--first-parent",
            "--no-renames",
            "--no-show-signature",
            "--no-color",
            "--raw",
            "--numstat",
            "--format=%H%x1f%an%x1f%ae%x1f%aI%x1f%P%x1f%B%x1e",
            hash,
        ],
    )
    .await?;
    let mut details = parse_commit_show(&output);
    if details.hash.is_empty() {
        details.hash = hash.into();
    }
    Ok(details)
}

pub async fn commit_file_diff_with_meta(
    repo: &str,
    hash: &str,
    file: &str,
    context: Option<u32>,
    ignore_whitespace: bool,
) -> CommitFileDiff {
    let image = is_image(file);
    let unified = format!("--unified={}", context.unwrap_or(3));
    let args = [
        "show",
        "-m",
        "--first-parent",
        "--no-show-signature",
        &unified,
        "--no-color",
        "--format=",
        hash,
        "--",
        file,
    ];
    let (text, whitespace_only) = raw_diff_text(repo, &args, ignore_whitespace)
        .await
        .unwrap_or_default();
    if whitespace_only {
        return CommitFileDiff {
            lines: Vec::new(),
            meta: DiffMeta {
                binary: false,
                image,
            },
        };
    }
    if !text.trim().is_empty() {
        return CommitFileDiff {
            lines: cap_diff_lines(parse_diff(&text, None)),
            meta: commit_diff_meta(&text, image),
        };
    }
    match read_blob_under(repo, &format!("{hash}:{file}"), MAX_SNAPSHOT_BYTES).await {
        None => CommitFileDiff {
            lines: Vec::new(),
            meta: DiffMeta {
                binary: false,
                image: false,
            },
        },
        Some(snapshot) => {
            let binary = snapshot.buf.as_deref().is_some_and(looks_binary);
            CommitFileDiff {
                lines: whole_file_lines(file, &snapshot, WholeFile::Ctx),
                meta: DiffMeta { binary, image },
            }
        }
    }
}

pub async fn diff_to_worktree(repo: &str, hash: &str, file: &str) -> Result<Vec<DiffLine>, String> {
    Ok(cap_diff_lines(parse_diff(
        &git(
            Path::new(repo),
            &["diff", hash, "--unified=3", "--no-color", "--", file],
        )
        .await?,
        None,
    )))
}

pub async fn commit_image(repo: &str, hash: &str, file: &str) -> Option<GitImage> {
    let data = git_bytes(
        Path::new(repo),
        &["cat-file", "blob", &format!("{hash}:{file}")],
    )
    .await
    .ok()?;
    (!data.is_empty()).then(|| GitImage {
        mime: mime_for(file),
        data,
    })
}

pub async fn commit_file_content(repo: &str, hash: &str, file: &str) -> FileContent {
    to_file_content(read_blob_under(repo, &format!("{hash}:{file}"), PREVIEW_MAX_BYTES).await)
}

// ---- undo journal (undo.ts) ----

#[derive(Clone, Debug)]
pub enum UndoKind {
    /// `reset --soft <head_before>` (commit / amend / revert).
    Commit { head_before: String },
    /// `reset --<mode> <head_before>`.
    Reset {
        head_before: String,
        mode: &'static str,
    },
    /// `stash store -m <message> <hash>` — brings a dropped stash back.
    DropStash { hash: String, message: String },
    /// `update-ref <ref> <old> <new>` (compare-and-swap) — a branch moved without touching the worktree.
    BranchTip {
        reference: String,
        old_tip: String,
        new_tip: String,
    },
}

#[derive(Clone, Debug)]
pub struct UndoEntry {
    pub id: u64,
    pub label: &'static str,
    pub done_message: &'static str,
    pub kind: UndoKind,
}

#[derive(Serialize)]
pub struct UndoPreview {
    pub id: u64,
    pub label: &'static str,
}

/// Per-repo undo stacks (last 10), keyed by repo path so a tab switch can never undo the wrong repository.
#[derive(Default)]
pub struct UndoJournal {
    stacks: Mutex<HashMap<String, Vec<UndoEntry>>>,
    next_id: AtomicU64,
}

const UNDO_STACK_LIMIT: usize = 10;

impl UndoJournal {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Vec<UndoEntry>>> {
        self.stacks.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn push(
        &self,
        repo: &str,
        label: &'static str,
        done_message: &'static str,
        kind: UndoKind,
    ) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let mut stacks = self.lock();
        let stack = stacks.entry(repo.into()).or_default();
        stack.push(UndoEntry {
            id,
            label,
            done_message,
            kind,
        });
        while stack.len() > UNDO_STACK_LIMIT {
            stack.remove(0);
        }
    }

    pub fn peek(&self, repo: &str) -> Option<UndoPreview> {
        self.lock()
            .get(repo)
            .and_then(|s| s.last())
            .map(|e| UndoPreview {
                id: e.id,
                label: e.label,
            })
    }

    pub fn forget(&self, repo: &str) {
        self.lock().remove(repo);
    }

    pub async fn undo(&self, repo: &str, id: u64) -> Result<String, String> {
        let top = self.lock().get(repo).and_then(|s| s.last().cloned());
        let Some(top) = top.filter(|t| t.id == id) else {
            return Err("Nothing to undo — the action expired".into());
        };
        if let UndoKind::Reset { mode: "hard", .. } = top.kind {
            let status = git(
                Path::new(repo),
                &["status", "--porcelain", "-b", "-u", "--null"],
            )
            .await?;
            if !parse_status(&status).files.is_empty() {
                return Err("Commit or stash your changes first — undo would discard them".into());
            }
        }
        if let UndoKind::BranchTip { reference, .. } = &top.kind {
            let branch = reference.strip_prefix("refs/heads/").unwrap_or(reference);
            let status = parse_status(
                &git(
                    Path::new(repo),
                    &["status", "--porcelain", "-b", "-u", "--null"],
                )
                .await?,
            );
            if status.current.as_deref() == Some(branch) && !status.files.is_empty() {
                return Err("Commit or stash your changes first — undo would discard them".into());
            }
        }
        if let Some(stack) = self.lock().get_mut(repo) {
            stack.pop();
        }
        match &top.kind {
            UndoKind::Commit { head_before } => {
                git(Path::new(repo), &["reset", "--soft", head_before]).await?
            }
            UndoKind::Reset { head_before, mode } => {
                git(
                    Path::new(repo),
                    &["reset", &format!("--{mode}"), head_before],
                )
                .await?
            }
            UndoKind::DropStash { hash, message } => {
                git(Path::new(repo), &["stash", "store", "-m", message, hash]).await?
            }
            UndoKind::BranchTip {
                reference,
                old_tip,
                new_tip,
            } => {
                git(
                    Path::new(repo),
                    &["update-ref", reference, old_tip, new_tip],
                )
                .await?
            }
        };
        Ok(top.done_message.into())
    }
}

async fn head(repo: &str) -> Option<String> {
    git(Path::new(repo), &["rev-parse", "HEAD"])
        .await
        .ok()
        .map(|h| h.trim().to_string())
        .filter(|h| !h.is_empty())
}

/// simple-git's `CommitResult.commit`: the short hash from `[branch (root-commit) abc1234] subject`.
fn parse_commit_hash(stdout: &str) -> Option<String> {
    let line = stdout.lines().find(|l| l.starts_with('['))?;
    let inside = line.strip_prefix('[')?.split(']').next()?;
    let hash = inside.split_whitespace().last()?;
    (!hash.is_empty()).then(|| hash.to_string())
}

pub async fn commit_message(
    repo: &str,
    message: &str,
    amend: bool,
    journal: &UndoJournal,
) -> Result<String, String> {
    if amend && message.trim().is_empty() {
        return Err("Enter a message to amend with".into());
    }
    let head_before = head(repo).await;
    let mut args = vec!["commit", "-m", message];
    if amend {
        args.push("--amend");
    }
    let out = git(Path::new(repo), &args).await?;
    let hash = parse_commit_hash(&out)
        .ok_or_else(|| "Nothing to commit — stage changes first".to_string())?;
    if let Some(head_before) = head_before {
        let (label, done) = if amend {
            ("amend", "Amend undone")
        } else {
            ("commit", "Commit undone")
        };
        journal.push(repo, label, done, UndoKind::Commit { head_before });
    }
    Ok(hash)
}

pub async fn revert_commit(repo: &str, hash: &str, journal: &UndoJournal) -> Result<(), String> {
    let head_before = head(repo).await;
    git(Path::new(repo), &["revert", "--no-edit", hash]).await?;
    if let Some(head_before) = head_before {
        journal.push(
            repo,
            "revert",
            "Revert undone",
            UndoKind::Commit { head_before },
        );
    }
    Ok(())
}

pub async fn checkout_commit(repo: &str, hash: &str) -> Result<(), String> {
    git(Path::new(repo), &["checkout", hash]).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commit_hash_from_summary_line() {
        assert_eq!(
            parse_commit_hash("[main abc1234] feat: x\n 1 file changed").as_deref(),
            Some("abc1234")
        );
        assert_eq!(
            parse_commit_hash("[main (root-commit) 0a1b2c3] init\n").as_deref(),
            Some("0a1b2c3")
        );
        assert_eq!(
            parse_commit_hash("On branch main\nnothing to commit, working tree clean\n"),
            None
        );
    }
}
