//! Merge, conflicts, cherry-pick, reset, squash and interactive rebase — the mirror of `src/main/git/conflicts.ts`, `rebase.ts`
//! and the merge/reset half of `branches.ts`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use super::commits::{UndoJournal, UndoKind};
use super::log::CommitNode;
use super::refs::repo_state;
use super::runner::{git, git_with_env};
use super::status::parse_status;
use super::util::{git_dir_for, is_binary_file};

async fn run(repo: &str, args: &[&str]) -> Result<String, String> {
    git(Path::new(repo), args).await
}

async fn is_dirty(repo: &str) -> Result<bool, String> {
    Ok(
        !parse_status(&run(repo, &["status", "--porcelain", "-b", "-u", "--null"]).await?)
            .files
            .is_empty(),
    )
}

async fn head(repo: &str) -> Option<String> {
    run(repo, &["rev-parse", "HEAD"])
        .await
        .ok()
        .map(|h| h.trim().to_string())
        .filter(|h| !h.is_empty())
}

// ---- merge-tree dry runs ----

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MergeCheck {
    pub supported: bool,
    pub fast_forward: bool,
    pub conflicts: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commits: Option<u64>,
}

impl MergeCheck {
    fn unsupported() -> Self {
        MergeCheck {
            supported: false,
            fast_forward: false,
            conflicts: vec![],
            commits: None,
        }
    }
    fn fast_forward() -> Self {
        MergeCheck {
            supported: true,
            fast_forward: true,
            conflicts: vec![],
            commits: None,
        }
    }
}

/// `git merge-tree --write-tree --name-only` output (`parseMergeTreeOutput`).
pub fn parse_merge_tree_output(stdout: &str) -> MergeCheck {
    let lines: Vec<&str> = stdout.split('\n').map(str::trim).collect();
    let mut conflicts: Vec<String> = lines
        .iter()
        .skip(1)
        .take_while(|l| !l.is_empty())
        .map(|l| l.to_string())
        .collect();
    if conflicts.is_empty() && lines.iter().any(|l| l.starts_with("CONFLICT")) {
        conflicts = lines
            .iter()
            .filter(|l| l.starts_with("CONFLICT"))
            .filter_map(|l| l.split("Merge conflict in ").nth(1))
            .map(|f| f.trim().to_string())
            .collect();
    }
    MergeCheck {
        supported: true,
        fast_forward: false,
        conflicts,
        commits: None,
    }
}

/// `merge-tree` exits 1 on conflicts with the report on stdout (and nothing on stderr, so the runner resolves). A real failure
/// (old git without `--write-tree`) means "unsupported".
async fn merge_tree(repo: &str, args: &[&str]) -> MergeCheck {
    match run(repo, args).await {
        Ok(stdout) if !stdout.trim().is_empty() => parse_merge_tree_output(&stdout),
        Ok(_) => MergeCheck::unsupported(),
        Err(text) => {
            // stdout + stderr: a conflict report still starts with the tree id.
            let first = text.lines().next().unwrap_or("");
            if first.len() >= 40 && first.chars().all(|c| c.is_ascii_hexdigit()) {
                return parse_merge_tree_output(&text);
            }
            let lower = text.to_lowercase();
            if !(lower.contains("unknown option")
                || lower.contains("unrecognized")
                || lower.contains("usage: git merge-tree"))
            {
                log::warn!(target: "git", "merge-tree check failed: {first}");
            }
            MergeCheck::unsupported()
        }
    }
}

async fn is_fast_forward(repo: &str, source: &str, target: &str) -> Result<bool, String> {
    let target_head = run(repo, &["rev-parse", "--verify", target])
        .await?
        .trim()
        .to_string();
    let base = run(repo, &["merge-base", target, source])
        .await?
        .trim()
        .to_string();
    Ok(base == target_head)
}

pub async fn merge_check(repo: &str, source: &str, target: &str) -> Result<MergeCheck, String> {
    let mut check = if is_fast_forward(repo, source, target).await? {
        MergeCheck::fast_forward()
    } else {
        merge_tree(
            repo,
            &["merge-tree", "--write-tree", "--name-only", target, source],
        )
        .await
    };
    check.commits = run(
        repo,
        &["rev-list", "--count", &format!("{target}..{source}")],
    )
    .await
    .ok()
    .and_then(|c| c.trim().parse().ok());
    Ok(check)
}

pub async fn cherry_pick_check(repo: &str, hash: &str, target: &str) -> Result<MergeCheck, String> {
    let (rev, tip) = (hash.trim(), target.trim());
    if rev.is_empty() || tip.is_empty() {
        return Err("A commit and a branch are required".into());
    }
    let parents = run(repo, &["show", "-s", "--format=%P", rev])
        .await
        .map_err(|_| {
            format!(
                "Unknown commit: {}",
                rev.chars().take(7).collect::<String>()
            )
        })?;
    let Some(base) = parents.split_whitespace().next().map(String::from) else {
        return Ok(MergeCheck::unsupported());
    };
    let merge_base = run(repo, &["merge-base", tip, rev])
        .await
        .map(|o| o.trim().to_string())
        .unwrap_or_default();
    let target_head = run(repo, &["rev-parse", "--verify", tip])
        .await
        .map(|o| o.trim().to_string())
        .unwrap_or_default();
    if !merge_base.is_empty()
        && !target_head.is_empty()
        && (merge_base == rev || merge_base.starts_with(rev))
    {
        return Ok(MergeCheck::fast_forward());
    }
    Ok(merge_tree(
        repo,
        &[
            "merge-tree",
            "--write-tree",
            "--name-only",
            &format!("--merge-base={base}"),
            tip,
            rev,
        ],
    )
    .await)
}

// ---- merges ----

/// simple-git's `merge()`: conflicts are a failure even though git exits 1 with an empty stderr (`CONFLICTS: file:reason, …`).
async fn merge_raw(dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut full = vec!["merge"];
    full.extend(args);
    let out = git(dir, &full).await?;
    let conflicts: Vec<String> = out
        .lines()
        .filter_map(|l| l.strip_prefix("CONFLICT ("))
        .map(|rest| {
            let (reason, tail) = rest.split_once("): ").unwrap_or((rest, ""));
            let file = tail.split("Merge conflict in ").nth(1).unwrap_or("null");
            format!("{}:{reason}", file.trim())
        })
        .collect();
    if !conflicts.is_empty() {
        return Err(format!("CONFLICTS: {}", conflicts.join(", ")));
    }
    Ok("success".into())
}

/// Merge `source` into `target` without switching branches when possible (`mergeInto`).
pub async fn merge_into(
    repo: &str,
    source: &str,
    target: &str,
    mode: &str,
    journal: &UndoJournal,
) -> Result<String, String> {
    let status = parse_status(&run(repo, &["status", "--porcelain", "-b", "-u", "--null"]).await?);
    if !status.files.is_empty() {
        return Err("Commit or stash your changes before merging".into());
    }
    if status.current.as_deref() == Some(target) {
        let head_before = head(repo).await;
        let mut args = vec![source];
        match mode {
            "no-ff" => args.push("--no-ff"),
            "ff-only" => args.push("--ff-only"),
            _ => {}
        }
        args.push("--no-edit");
        let result = merge_raw(Path::new(repo), &args).await?;
        if let Some(head_before) = head_before {
            journal.push(
                repo,
                "merge",
                "Merge undone",
                UndoKind::Reset {
                    head_before,
                    mode: "hard",
                },
            );
        }
        return Ok(result);
    }
    let reference = format!("refs/heads/{target}");
    let old_tip = run(repo, &["rev-parse", "--verify", &reference])
        .await
        .ok()
        .map(|o| o.trim().to_string());
    let journal_tip = || async {
        let Some(old_tip) = old_tip.clone() else {
            return;
        };
        if let Ok(new_tip) = run(repo, &["rev-parse", "--verify", &reference])
            .await
            .map(|o| o.trim().to_string())
            && new_tip != old_tip
        {
            journal.push(
                repo,
                "merge",
                "Merge undone",
                UndoKind::BranchTip {
                    reference: reference.clone(),
                    old_tip,
                    new_tip,
                },
            );
        }
    };
    let ff = is_fast_forward(repo, source, target).await?;
    if mode == "ff-only" && !ff {
        return Err(format!(
            "\"{target}\" cannot be fast-forwarded to \"{source}\""
        ));
    }
    if mode == "ff-only" || (mode == "default" && ff) {
        run(
            repo,
            &[
                "fetch",
                ".",
                &format!("refs/heads/{source}:refs/heads/{target}"),
            ],
        )
        .await?;
        journal_tip().await;
        return Ok(format!("Fast-forwarded {target} to {source}"));
    }
    let tmp =
        std::env::temp_dir().join(format!("git-cano-merge-{}-{}", std::process::id(), nanos()));
    let tmp_str = tmp.to_string_lossy().into_owned();
    let worktree = async {
        run(repo, &["worktree", "add", &tmp_str, target]).await?;
        let args: &[&str] = if mode == "no-ff" {
            &[source, "--no-ff", "--no-edit"]
        } else {
            &[source, "--no-edit"]
        };
        merge_raw(&tmp, args).await
    }
    .await;
    if worktree.is_err() {
        let _ = git(&tmp, &["merge", "--abort"]).await;
    }
    if run(repo, &["worktree", "remove", "--force", &tmp_str])
        .await
        .is_err()
    {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    match worktree {
        Ok(_) => {
            journal_tip().await;
            Ok("Merged".into())
        }
        Err(_) => {
            // Conflicted (or unsupported) — resolve in the main repo so the conflict banner sees the state.
            run(repo, &["checkout", target]).await?;
            merge_raw(Path::new(repo), &[source, "--no-edit"]).await
        }
    }
}

fn nanos() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

// ---- conflicts ----

#[derive(Debug, Serialize)]
pub struct ConflictVersions {
    pub ours: Option<String>,
    pub base: Option<String>,
    pub theirs: Option<String>,
    pub binary: bool,
}

pub async fn checkout_side(repo: &str, file: &str, side: &str) -> Result<(), String> {
    run(
        repo,
        &[
            "checkout",
            if side == "ours" { "--ours" } else { "--theirs" },
            "--",
            file,
        ],
    )
    .await?;
    run(repo, &["add", file]).await.map(|_| ())
}

pub fn read_conflict_file(repo: &str, file: &str) -> Option<String> {
    std::fs::read_to_string(Path::new(repo).join(file)).ok()
}

pub async fn conflict_versions(repo: &str, file: &str) -> ConflictVersions {
    if is_binary_file(repo, file) {
        return ConflictVersions {
            ours: None,
            base: None,
            theirs: None,
            binary: true,
        };
    }
    let stage = |n: u8| async move { run(repo, &["show", &format!(":{n}:{file}")]).await.ok() };
    let (ours, base, theirs) = tokio::join!(stage(2), stage(1), stage(3));
    ConflictVersions {
        ours,
        base,
        theirs,
        binary: false,
    }
}

pub async fn save_resolved_file(repo: &str, file: &str, content: &str) -> Result<(), String> {
    if content.contains("<<<<<<<") || content.contains(">>>>>>>") {
        return Err("File still contains conflict markers".into());
    }
    std::fs::write(Path::new(repo).join(file), content).map_err(|e| e.to_string())?;
    run(repo, &["add", file]).await.map(|_| ())
}

pub async fn mark_resolved(repo: &str, files: &[String]) -> Result<(), String> {
    let mut args = vec!["add"];
    args.extend(files.iter().map(String::as_str));
    run(repo, &args).await.map(|_| ())
}

const NON_INTERACTIVE: &[(&str, &str)] = &[("GIT_EDITOR", "true")];

pub async fn continue_merge(repo: &str) -> Result<(), String> {
    run(repo, &["commit", "--no-edit"]).await.map(|_| ())
}

pub async fn abort_merge(repo: &str) -> Result<(), String> {
    run(repo, &["merge", "--abort"]).await.map(|_| ())
}

// ---- cherry-pick / reset ----

pub async fn cherry_pick(repo: &str, hash: &str, journal: &UndoJournal) -> Result<(), String> {
    let clean = !is_dirty(repo).await?;
    let head_before = head(repo).await;
    if run(repo, &["cherry-pick", hash]).await.is_err() {
        return Err(if repo_state(repo).cherry_picking {
            "Cherry-pick stopped due to conflicts. Resolve them, then continue.".into()
        } else {
            "Cherry-pick failed".into()
        });
    }
    if clean && let Some(head_before) = head_before {
        journal.push(
            repo,
            "cherry-pick",
            "Cherry-pick undone",
            UndoKind::Reset {
                head_before,
                mode: "hard",
            },
        );
    }
    Ok(())
}

pub async fn cherry_pick_continue(repo: &str) -> Result<(), String> {
    git_with_env(
        Path::new(repo),
        &["cherry-pick", "--continue"],
        NON_INTERACTIVE,
    )
    .await
    .map(|_| ())
}

pub async fn cherry_pick_abort(repo: &str) -> Result<(), String> {
    run(repo, &["cherry-pick", "--abort"]).await.map(|_| ())
}

pub async fn reset_to(
    repo: &str,
    target: &str,
    mode: &str,
    journal: &UndoJournal,
) -> Result<(), String> {
    let mode: &'static str = match mode {
        "soft" => "soft",
        "hard" => "hard",
        _ => "mixed",
    };
    let head_before = head(repo).await;
    run(repo, &["reset", &format!("--{mode}"), target]).await?;
    // A hard reset's discarded work is gone for good, so only soft/mixed resets are undoable.
    if mode != "hard"
        && let Some(head_before) = head_before
    {
        let label = if mode == "soft" {
            "reset (soft)"
        } else {
            "reset (mixed)"
        };
        journal.push(
            repo,
            label,
            "Reset undone",
            UndoKind::Reset { head_before, mode },
        );
    }
    Ok(())
}

// ---- squash ----

#[derive(Debug, Serialize)]
pub struct DiffStat {
    pub files: u64,
    pub additions: u64,
    pub deletions: u64,
}

pub fn parse_short_stat(text: &str) -> DiffStat {
    let count = |keys: &[&str]| -> u64 {
        for key in keys {
            if let Some(at) = text.find(key) {
                let digits: String = text[..at]
                    .trim_end()
                    .chars()
                    .rev()
                    .take_while(char::is_ascii_digit)
                    .collect();
                return digits
                    .chars()
                    .rev()
                    .collect::<String>()
                    .parse()
                    .unwrap_or(0);
            }
        }
        0
    };
    DiffStat {
        files: count(&[" files changed", " file changed"]),
        additions: count(&[" insertions(+)", " insertion(+)"]),
        deletions: count(&[" deletions(-)", " deletion(-)"]),
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SquashPlan {
    pub base: String,
    pub target: String,
    pub commits: Vec<SquashCommit>,
    pub default_message: String,
    pub dirty: bool,
    pub stats: DiffStat,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SquashCommit {
    pub hash: String,
    pub short_hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub date: String,
    pub subject: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    pub refs: Vec<String>,
    pub lane: usize,
}

pub async fn squash_plan(repo: &str, target_hash: &str) -> Result<SquashPlan, String> {
    if target_hash.trim().is_empty() {
        return Err("A commit is required".into());
    }
    let target = run(repo, &["rev-parse", "--verify", target_hash.trim()])
        .await?
        .trim()
        .to_string();
    let head_now = run(repo, &["rev-parse", "HEAD"]).await?.trim().to_string();
    if target == head_now {
        return Err("Select an older commit — there is nothing to squash".into());
    }
    let base = run(repo, &["rev-parse", &format!("{target}^")])
        .await
        .map_err(|_| "Cannot squash the root commit".to_string())?;
    let base = base.trim().to_string();
    run(repo, &["merge-base", "--is-ancestor", &target, "HEAD"])
        .await
        .map_err(|_| "Only commits on the current branch can be squashed".to_string())?;
    let text = run(
        repo,
        &[
            "log",
            "--reverse",
            "--pretty=format:%H%x1f%P%x1f%h%x1f%an%x1f%aI%x1f%s%x1f%b%x1e",
            &format!("{base}..HEAD"),
            "--",
        ],
    )
    .await?;
    let commits: Vec<SquashCommit> = text
        .split('\x1e')
        .map(|l| l.strip_prefix('\n').unwrap_or(l))
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            let f: Vec<&str> = line.split('\x1f').collect();
            let g = |i: usize| f.get(i).copied().unwrap_or("").to_string();
            SquashCommit {
                hash: g(0),
                parents: g(1)
                    .split(' ')
                    .filter(|p| !p.is_empty())
                    .map(String::from)
                    .collect(),
                short_hash: g(2),
                author: g(3),
                date: g(4),
                subject: g(5),
                body: Some(g(6).trim().to_string()).filter(|b| !b.is_empty()),
                refs: vec![],
                lane: 0,
            }
        })
        .collect();
    if commits.len() < 2 {
        return Err("Select an older commit — there is nothing to squash".into());
    }
    if commits.iter().any(|c| c.parents.len() > 1) {
        return Err("Merge commits cannot be squashed".into());
    }
    let dirty = is_dirty(repo).await?;
    let stats = parse_short_stat(&run(repo, &["diff", "--shortstat", &base, "HEAD"]).await?);
    Ok(SquashPlan {
        default_message: commits[0].subject.clone(),
        base,
        target,
        commits,
        dirty,
        stats,
    })
}

pub async fn squash_commits(
    repo: &str,
    base_hash: &str,
    message: &str,
    journal: &UndoJournal,
) -> Result<String, String> {
    let (base, trimmed) = (base_hash.trim(), message.trim());
    if base.is_empty() {
        return Err("A base commit is required".into());
    }
    if trimmed.is_empty() {
        return Err("Enter a commit message".into());
    }
    run(repo, &["rev-parse", "--verify", base]).await?;
    if is_dirty(repo).await? {
        return Err("Commit or stash your changes first".into());
    }
    let head_before = run(repo, &["rev-parse", "HEAD"]).await?.trim().to_string();
    run(repo, &["merge-base", "--is-ancestor", base, "HEAD"])
        .await
        .map_err(|_| "The base commit is no longer on this branch".to_string())?;
    let count: u64 = run(repo, &["rev-list", "--count", &format!("{base}..HEAD")])
        .await?
        .trim()
        .parse()
        .unwrap_or(0);
    if count < 2 {
        return Err("There is nothing to squash".into());
    }
    let parents = run(
        repo,
        &["log", "--pretty=format:%P", &format!("{base}..HEAD"), "--"],
    )
    .await?;
    if parents.lines().any(|l| l.split_whitespace().count() > 1) {
        return Err("Merge commits cannot be squashed".into());
    }
    run(repo, &["reset", "--soft", base]).await?;
    run(repo, &["commit", "-m", trimmed]).await?;
    journal.push(
        repo,
        "squash",
        "Squash undone",
        UndoKind::Commit { head_before },
    );
    Ok(run(repo, &["rev-parse", "HEAD"]).await?.trim().to_string())
}

// ---- interactive rebase ----

/// Original HEAD per repo while an interactive rebase is paused, so completion can be journaled for Undo.
#[derive(Default)]
pub struct InteractiveRebases(Mutex<HashMap<String, String>>);

impl InteractiveRebases {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, String>> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }
    /// Rebase finished or failed: drop the entry and its plan file.
    pub fn forget(&self, repo: &str) {
        self.lock().remove(repo);
        let _ = std::fs::remove_file(plan_path(repo));
    }

    /// Repo closed: drop only the in-memory entry (like the Electron map); the plan file stays for a paused rebase.
    pub fn drop_entry(&self, repo: &str) {
        self.lock().remove(repo);
    }
}

pub const REBASE_EDITOR_FLAG: &str = "--git-cano-rebase-editor";

fn plan_path(repo: &str) -> PathBuf {
    git_dir_for(repo).join("git-cano-rebase-plan.json")
}

pub fn rebase_in_progress(repo: &str) -> bool {
    let dir = git_dir_for(repo);
    dir.join("rebase-merge").exists() || dir.join("rebase-apply").exists()
}

#[derive(Serialize, Deserialize, Default)]
struct RebasePlanFile {
    todo: String,
    #[serde(default)]
    messages: HashMap<String, String>,
}

/// Editor env: this app's own binary acts as `GIT_SEQUENCE_EDITOR` (writes our todo) and `GIT_EDITOR` (writes reword/squash
/// messages) — the role the Electron build gives a Node helper run through `ELECTRON_RUN_AS_NODE`.
fn rebase_editor_env(plan: &Path) -> Vec<(String, String)> {
    // Forward slashes: git runs the editor through sh, where Windows backslashes would be escapes.
    let exe = editor_exe().to_string_lossy().replace('\\', "/");
    let editor = format!("\"{exe}\" {REBASE_EDITOR_FLAG}");
    vec![
        ("GIT_SEQUENCE_EDITOR".into(), editor.clone()),
        ("GIT_EDITOR".into(), editor),
        (
            "GITCANO_REBASE_PLAN".into(),
            plan.to_string_lossy().into_owned(),
        ),
    ]
}

#[cfg(not(test))]
fn editor_exe() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}

/// Under `cargo test` the current exe is the test harness — point git at the app binary cargo builds into the profile dir
/// (found by walking up from the harness, whose exact location varies between cargo versions).
#[cfg(test)]
fn editor_exe() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let name = format!("git-cano{}", std::env::consts::EXE_SUFFIX);
    exe.ancestors()
        .skip(1)
        .map(|dir| dir.join(&name))
        .find(|candidate| candidate.is_file() && *candidate != exe)
        .unwrap_or_default()
}

#[cfg(test)]
pub fn editor_exe_for_tests() -> PathBuf {
    editor_exe()
}

/// Entry point when git launches us as the editor (see `main.rs`). Never fails git: always exits 0.
pub fn run_rebase_editor(target: Option<&str>) -> i32 {
    let Some(target) = target else { return 0 };
    let plan: Option<RebasePlanFile> = std::env::var_os("GITCANO_REBASE_PLAN")
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|text| serde_json::from_str(&text).ok());
    let Some(plan) = plan else { return 0 };
    let name = Path::new(target)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if name == "git-rebase-todo" {
        let _ = std::fs::write(target, &plan.todo);
    } else if name == "COMMIT_EDITMSG" || name == "message" {
        let text = std::fs::read_to_string(target).unwrap_or_default();
        if let Some(message) = message_for_edit(&text, &plan.messages) {
            let _ = std::fs::write(target, format!("{message}\n"));
        }
    }
    0
}

/// The message for the last `reword`/`squash` in COMMIT_EDITMSG's "Last command(s) done" block (a squash followed by fixups opens
/// the editor once and the block ends with the fixup — so the last reword/squash wins).
fn message_for_edit(editmsg: &str, messages: &HashMap<String, String>) -> Option<String> {
    let mut in_done = false;
    let mut current = String::new();
    for line in editmsg.split('\n') {
        let trimmed = line.trim_start_matches('#').trim_start();
        if line.starts_with('#')
            && (trimmed.starts_with("Last command done")
                || trimmed.starts_with("Last commands done"))
        {
            in_done = true;
            continue;
        }
        if in_done && line.starts_with('#') {
            let mut words = trimmed.split_whitespace();
            if let (Some(cmd), Some(hash)) = (words.next(), words.next())
                && (cmd == "reword" || cmd == "squash")
                && hash.len() >= 7
                && hash
                    .chars()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            {
                current = hash.to_string();
                continue;
            }
            if trimmed.starts_with("Next command") {
                in_done = false;
            }
        }
    }
    if current.is_empty() {
        return None;
    }
    messages
        .iter()
        .find(|(hash, _)| {
            *hash == &current
                || hash.starts_with(&current)
                || current.starts_with(&hash[..hash.len().min(7)])
        })
        .map(|(_, m)| m.clone())
}

#[derive(Debug, Deserialize)]
pub struct RebaseEntry {
    pub command: String,
    pub hash: String,
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct RebaseOutcome {
    pub completed: bool,
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct RebaseContinueResult {
    pub completed: bool,
    pub undoable: bool,
}

pub async fn rebase_plan(repo: &str, base_ref: &str) -> Result<Vec<CommitNode>, String> {
    let text = run(
        repo,
        &[
            "log",
            "--no-merges",
            "--reverse",
            "--pretty=format:%H\x1f%h\x1f%an\x1f%aI\x1f%s\x1e",
            &format!("{base_ref}..HEAD"),
            "--",
        ],
    )
    .await?;
    Ok(text
        .split('\x1e')
        .map(|l| l.strip_prefix('\n').unwrap_or(l))
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            let f: Vec<&str> = line.split('\x1f').collect();
            let g = |i: usize| f.get(i).copied().unwrap_or("").to_string();
            CommitNode {
                hash: g(0),
                short_hash: g(1),
                parents: vec![],
                author: g(2),
                author_email: None,
                date: g(3),
                subject: g(4),
                has_body: None,
                refs: vec![],
                lane: 0,
            }
        })
        .collect())
}

pub async fn start_interactive_rebase(
    repo: &str,
    base_ref: &str,
    entries: &[RebaseEntry],
    rebases: &InteractiveRebases,
    journal: &UndoJournal,
) -> Result<RebaseOutcome, String> {
    let base = base_ref.trim();
    if base.is_empty() {
        return Err("A base branch is required".into());
    }
    if entries.is_empty() {
        return Err("Nothing to rebase".into());
    }
    let dir = git_dir_for(repo);
    if rebase_in_progress(repo)
        || dir.join("MERGE_HEAD").exists()
        || dir.join("CHERRY_PICK_HEAD").exists()
    {
        return Err("Finish or abort the current operation first".into());
    }
    if is_dirty(repo).await? {
        return Err("Commit or stash your changes first".into());
    }
    let orig_head = run(repo, &["rev-parse", "HEAD"]).await?.trim().to_string();
    let plan = plan_path(repo);
    let todo = entries
        .iter()
        .map(|e| format!("{} {}", e.command, e.hash))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let messages = entries
        .iter()
        .filter(|e| e.command == "reword" || e.command == "squash")
        .filter_map(|e| {
            e.message
                .as_deref()
                .map(str::trim)
                .filter(|m| !m.is_empty())
                .map(|m| (e.hash.clone(), m.to_string()))
        })
        .collect();
    std::fs::write(
        &plan,
        serde_json::to_string(&RebasePlanFile { todo, messages }).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    rebases.lock().insert(repo.into(), orig_head.clone());
    let env = rebase_editor_env(&plan);
    let env_refs: Vec<(&str, &str)> = env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    if let Err(error) = git_with_env(
        Path::new(repo),
        &["rebase", "-i", "--empty=keep", base],
        &env_refs,
    )
    .await
        && !rebase_in_progress(repo)
    {
        rebases.forget(repo);
        return Err(error);
    }
    if rebase_in_progress(repo) {
        return Ok(RebaseOutcome {
            completed: false,
            message: "Rebase paused — resolve any conflicts, then Continue".into(),
        });
    }
    journal.push(
        repo,
        "rebase",
        "Rebase undone",
        UndoKind::Reset {
            head_before: orig_head,
            mode: "hard",
        },
    );
    rebases.forget(repo);
    let replayed = entries.iter().filter(|e| e.command != "drop").count();
    Ok(RebaseOutcome {
        completed: true,
        message: format!("Interactive rebase complete ({replayed} commits)"),
    })
}

pub async fn rebase_continue(
    repo: &str,
    rebases: &InteractiveRebases,
    journal: &UndoJournal,
) -> Result<RebaseContinueResult, String> {
    let orig_head = rebases.lock().get(repo).cloned();
    let plan = plan_path(repo);
    // Keep the helper while an interactive rebase is paused (later reword/squash steps still need it).
    let env: Vec<(String, String)> = if orig_head.is_some() && plan.exists() {
        rebase_editor_env(&plan)
    } else {
        vec![("GIT_EDITOR".into(), "true".into())]
    };
    let env_refs: Vec<(&str, &str)> = env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    if let Err(error) = git_with_env(Path::new(repo), &["rebase", "--continue"], &env_refs).await {
        if !rebase_in_progress(repo) {
            rebases.forget(repo);
            return Err(error);
        }
        return Ok(RebaseContinueResult {
            completed: false,
            undoable: false,
        });
    }
    if rebase_in_progress(repo) {
        return Ok(RebaseContinueResult {
            completed: false,
            undoable: false,
        });
    }
    if let Some(head_before) = orig_head.clone() {
        journal.push(
            repo,
            "rebase",
            "Rebase undone",
            UndoKind::Reset {
                head_before,
                mode: "hard",
            },
        );
    }
    rebases.forget(repo);
    Ok(RebaseContinueResult {
        completed: true,
        undoable: orig_head.is_some(),
    })
}

pub async fn rebase_abort(repo: &str, rebases: &InteractiveRebases) -> Result<(), String> {
    let result = git_with_env(Path::new(repo), &["rebase", "--abort"], NON_INTERACTIVE).await;
    rebases.forget(repo);
    result.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_tree_output_cases() {
        assert_eq!(
            parse_merge_tree_output("abc\n").conflicts,
            Vec::<String>::new()
        );
        assert_eq!(
            parse_merge_tree_output(
                "abc\na.txt\nb.txt\n\nCONFLICT (content): Merge conflict in a.txt\n"
            )
            .conflicts,
            vec!["a.txt", "b.txt"]
        );
        assert_eq!(
            parse_merge_tree_output("abc\n\nCONFLICT (content): Merge conflict in c.txt\n")
                .conflicts,
            vec!["c.txt"]
        );
    }

    #[test]
    fn short_stat_forms() {
        let s = parse_short_stat(" 3 files changed, 12 insertions(+), 4 deletions(-)\n");
        assert_eq!((s.files, s.additions, s.deletions), (3, 12, 4));
        let s = parse_short_stat(" 1 file changed, 1 deletion(-)\n");
        assert_eq!((s.files, s.additions, s.deletions), (1, 0, 1));
        let s = parse_short_stat("");
        assert_eq!((s.files, s.additions, s.deletions), (0, 0, 0));
    }

    #[test]
    fn editmsg_picks_last_reword_or_squash() {
        let messages = HashMap::from([("abcdef1234".to_string(), "new msg".to_string())]);
        let editmsg = "x\n# This is a combination of 2 commits.\n# Last commands done (2 commands done):\n#    squash abcdef1 two\n#    fixup 1111111 three\n# Next command to do:\n#    pick 2222222\n";
        assert_eq!(
            message_for_edit(editmsg, &messages).as_deref(),
            Some("new msg")
        );
        assert_eq!(
            message_for_edit(
                "# Last command done (1 command done):\n#    pick abcdef1 x\n",
                &messages
            ),
            None
        );
    }
}
