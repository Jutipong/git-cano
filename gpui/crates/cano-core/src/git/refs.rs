//! Branches, tags, stash list, remote presence and merge/rebase state — the read side of `branches.ts`, `tags.ts`, `stash.ts`,
//! `remotes.ts` and `getRepoState()` in `conflicts.ts`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use serde::Serialize;

use super::runner::git;
use super::util::{git_dir_for, resolve_git_dir};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BranchInfo {
    pub name: String,
    pub current: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detached: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit_hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ahead: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub behind: Option<u32>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct BranchList {
    pub local: Vec<BranchInfo>,
    pub remote: Vec<BranchInfo>,
}

fn count_after(text: &str, key: &str) -> Option<u32> {
    let at = text.find(key)?;
    text[at + key.len()..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .ok()
}

/// `for-each-ref --format=%(refname)|%(upstream:track)|%(objectname)|%(HEAD)` → local/remote lists; a detached HEAD (read from the
/// HEAD file) is prepended as a pseudo-branch.
pub fn parse_branches(text: &str, head_file: &str) -> BranchList {
    let mut local = Vec::new();
    let mut remote = Vec::new();
    for line in text.split('\n') {
        if line.trim().is_empty() {
            continue;
        }
        let mut parts = line.split('|');
        let refname = parts.next().unwrap_or("");
        let track = parts.next().unwrap_or("");
        let hash = parts.next().unwrap_or("");
        let head = parts.next().unwrap_or("");
        if refname.is_empty() || refname.ends_with("/HEAD") {
            continue;
        }
        let (is_remote, name) = match refname.strip_prefix("refs/remotes/") {
            Some(n) => (true, n),
            None => (
                false,
                refname.strip_prefix("refs/heads/").unwrap_or(refname),
            ),
        };
        if name.is_empty() || name.contains("->") {
            continue;
        }
        let info = BranchInfo {
            name: name.into(),
            current: head == "*",
            detached: None,
            commit_hash: Some(hash.to_string()).filter(|h| !h.is_empty()),
            ahead: count_after(track, "ahead "),
            behind: count_after(track, "behind "),
        };
        if is_remote {
            remote.push(info)
        } else {
            local.push(info)
        }
    }
    let head = head_file.trim();
    if !head.is_empty() && !head.starts_with("ref:") && !local.iter().any(|b| b.current) {
        local.insert(
            0,
            BranchInfo {
                name: head.chars().take(7).collect(),
                current: true,
                detached: Some(true),
                commit_hash: Some(head.into()),
                ahead: None,
                behind: None,
            },
        );
    }
    BranchList { local, remote }
}

/// Per-repo MRU caches (branch list, remote presence) — bounded like the Electron maps.
#[derive(Default)]
pub struct RefCaches {
    branches: Mutex<Vec<(String, BranchList)>>,
    has_remote: Mutex<HashMap<String, bool>>,
}

const BRANCH_CACHE_MAX_REPOS: usize = 6;

impl RefCaches {
    pub fn cached_branches(&self, repo: &str) -> Option<BranchList> {
        self.branches
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .find(|(p, _)| p == repo)
            .map(|(_, b)| b.clone())
    }

    fn store_branches(&self, repo: &str, list: &BranchList) {
        let mut entries = self.branches.lock().unwrap_or_else(|p| p.into_inner());
        entries.retain(|(p, _)| p != repo);
        entries.push((repo.into(), list.clone()));
        while entries.len() > BRANCH_CACHE_MAX_REPOS {
            entries.remove(0);
        }
    }

    pub fn forget_remote(&self, repo: &str) {
        self.has_remote
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(repo);
    }
}

pub async fn list_branches(repo: &str, caches: &RefCaches) -> Result<BranchList, String> {
    let text = git(
        Path::new(repo),
        &[
            "for-each-ref",
            "--format=%(refname)|%(upstream:track)|%(objectname)|%(HEAD)",
            "refs/heads",
            "refs/remotes",
        ],
    )
    .await?;
    let head = std::fs::read_to_string(resolve_git_dir(repo).join("HEAD")).unwrap_or_default();
    let list = parse_branches(&text, &head);
    caches.store_branches(repo, &list);
    Ok(list)
}

#[derive(Debug, Serialize, PartialEq)]
pub struct TagRef {
    pub name: String,
    pub hash: String,
}

pub async fn list_tags(repo: &str) -> Result<Vec<TagRef>, String> {
    let text = git(
        Path::new(repo),
        &[
            "for-each-ref",
            "refs/tags",
            "--sort=refname",
            "--sort=-creatordate",
            "--format=%(refname:lstrip=2)\x1f%(*objectname)\x1f%(objectname)",
        ],
    )
    .await?;
    Ok(text
        .split('\n')
        .filter(|l| !l.is_empty())
        .map(|line| {
            let mut f = line.split('\x1f');
            let name = f.next().unwrap_or("").to_string();
            let peeled = f.next().unwrap_or("");
            let object = f.next().unwrap_or("");
            TagRef {
                name,
                hash: if peeled.is_empty() {
                    object.into()
                } else {
                    peeled.into()
                },
            }
        })
        .collect())
}

#[derive(Debug, Serialize, PartialEq)]
pub struct StashEntry {
    pub index: u32,
    pub hash: String,
    pub date: String,
    pub message: String,
}

/// `stash list --format=%gd%x00%H%x00%ci%x00%B`, records split before each `stash@{`.
pub fn parse_stashes(raw: &str) -> Vec<StashEntry> {
    let mut records: Vec<String> = Vec::new();
    for (i, piece) in raw.split("\nstash@{").enumerate() {
        if piece.is_empty() {
            continue;
        }
        records.push(if i == 0 {
            piece.to_string()
        } else {
            format!("stash@{{{piece}")
        });
    }
    records
        .into_iter()
        .map(|line| {
            let parts: Vec<&str> = line.split('\0').collect();
            let index = parts
                .first()
                .and_then(|r| r.strip_prefix("stash@{"))
                .and_then(|r| r.split('}').next())
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
            StashEntry {
                index,
                hash: parts.get(1).copied().unwrap_or("").into(),
                date: parts.get(2).copied().unwrap_or("").into(),
                message: parts
                    .get(3..)
                    .map(|m| m.join("\0"))
                    .unwrap_or_default()
                    .trim_end()
                    .into(),
            }
        })
        .collect()
}

pub async fn list_stashes(repo: &str) -> Result<Vec<StashEntry>, String> {
    Ok(parse_stashes(
        &git(
            Path::new(repo),
            &["stash", "list", "--format=%gd%x00%H%x00%ci%x00%B"],
        )
        .await?,
    ))
}

pub async fn has_remote(repo: &str, caches: &RefCaches) -> Result<bool, String> {
    if let Some(v) = caches
        .has_remote
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(repo)
    {
        return Ok(*v);
    }
    let value = git(Path::new(repo), &["remote"])
        .await?
        .lines()
        .any(|l| !l.trim().is_empty());
    caches
        .has_remote
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(repo.into(), value);
    Ok(value)
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RepoState {
    pub merging: bool,
    pub rebasing: bool,
    pub cherry_picking: bool,
    pub merge_source: Option<String>,
    pub cherry_pick_source: Option<String>,
}

fn short_head(path: &Path) -> Option<String> {
    let hash: String = std::fs::read_to_string(path)
        .ok()?
        .trim()
        .chars()
        .take(7)
        .collect();
    (!hash.is_empty()).then_some(hash)
}

fn merge_source_name(git_dir: &Path) -> Option<String> {
    if let Ok(msg) = std::fs::read_to_string(git_dir.join("MERGE_MSG")) {
        let first = msg.split('\n').next().unwrap_or("");
        if let Some(rest) = first.strip_prefix("Merge ") {
            let rest = rest.strip_prefix("remote-tracking ").unwrap_or(rest);
            for kind in ["branch '", "tag '", "commit '"] {
                if let Some(name) = rest.strip_prefix(kind).and_then(|r| r.split('\'').next())
                    && !name.is_empty()
                {
                    return Some(name.into());
                }
            }
        }
    }
    short_head(&git_dir.join("MERGE_HEAD"))
}

pub fn repo_state(repo: &str) -> RepoState {
    let git_dir = git_dir_for(repo);
    let merging = git_dir.join("MERGE_HEAD").exists();
    let cherry_picking = git_dir.join("CHERRY_PICK_HEAD").exists();
    RepoState {
        merging,
        rebasing: git_dir.join("rebase-merge").exists() || git_dir.join("rebase-apply").exists(),
        cherry_picking,
        merge_source: if merging {
            merge_source_name(&git_dir)
        } else {
            None
        },
        cherry_pick_source: if cherry_picking {
            short_head(&git_dir.join("CHERRY_PICK_HEAD"))
        } else {
            None
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branches_parse_tracking_remote_head_and_detached() {
        let text = "refs/heads/main|[ahead 2, behind 1]|aaa|*\nrefs/heads/dev||bbb| \nrefs/remotes/origin/HEAD||ccc| \nrefs/remotes/origin/main||ddd| \n";
        let list = parse_branches(text, "ref: refs/heads/main\n");
        assert_eq!(list.local.len(), 2);
        assert_eq!(
            (
                list.local[0].ahead,
                list.local[0].behind,
                list.local[0].current
            ),
            (Some(2), Some(1), true)
        );
        assert_eq!(
            list.remote
                .iter()
                .map(|b| b.name.as_str())
                .collect::<Vec<_>>(),
            vec!["origin/main"]
        );
        let detached = parse_branches("refs/heads/main||aaa| \n", "0123456789abcdef\n");
        assert_eq!(detached.local[0].name, "0123456");
        assert_eq!(detached.local[0].detached, Some(true));
    }

    #[test]
    fn stash_list_splits_records_and_keeps_multiline_messages() {
        let raw = "stash@{0}\0h0\x002026-01-01 00:00:00 +0000\0On main: wip\n\nmore\n\nstash@{1}\0h1\x002026-01-02 00:00:00 +0000\0second\n";
        let s = parse_stashes(raw);
        assert_eq!(s.len(), 2);
        assert_eq!(
            (s[0].index, s[0].hash.as_str(), s[0].message.as_str()),
            (0, "h0", "On main: wip\n\nmore")
        );
        assert_eq!((s[1].index, s[1].message.as_str()), (1, "second"));
        assert!(parse_stashes("").is_empty());
    }
}
