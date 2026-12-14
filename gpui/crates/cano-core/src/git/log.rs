//! Commit log for the graph — the mirror of `src/main/git/history.ts` (log loaders + cache), `parseLog` / `normalizeRef` /
//! `orderParentsAfterChildren` from `src/main/parsers.ts` and `assignLanes` from `src/shared/lanes.ts`.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;

use serde::Serialize;

use super::runner::git;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CommitNode {
    pub hash: String,
    pub short_hash: String,
    pub parents: Vec<String>,
    pub author: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author_email: Option<String>,
    pub date: String,
    pub subject: String,
    /// Presence marker only (`%<(1,trunc)%b`) — the body is fetched lazily through `commit:body`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_body: Option<bool>,
    pub refs: Vec<String>,
    pub lane: usize,
}

const SEP: char = '\x1f';
const REC: char = '\x1e';

fn pretty_format() -> String {
    format!(
        "--pretty=format:{}{REC}",
        [
            "%H",
            "%P",
            "%h",
            "%an",
            "%aE",
            "%ad",
            "%d",
            "%s",
            "%<(1,trunc)%b"
        ]
        .join(&SEP.to_string())
    )
}

fn log_args(limit: usize, skip: usize) -> Vec<String> {
    let mut args: Vec<String> = [
        "log",
        "--branches",
        "--remotes",
        "--tags",
        "--decorate=full",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    args.push(pretty_format());
    args.push("--date=iso".into());
    args.push(format!("--max-count={limit}"));
    if skip > 0 {
        args.push(format!("--skip={skip}"));
    }
    args.push("--".into());
    args
}

fn solo_log_args(branch: &str, limit: usize, skip: usize) -> Vec<String> {
    let mut args = vec![
        "log".to_string(),
        branch.to_string(),
        "--decorate=full".into(),
        pretty_format(),
        "--date=iso".into(),
    ];
    args.push(format!("--max-count={limit}"));
    if skip > 0 {
        args.push(format!("--skip={skip}"));
    }
    args.push("--".into());
    args
}

pub fn normalize_ref(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(target) = s.strip_prefix("HEAD -> ") {
        let target = target.trim();
        return Some(format!(
            "HEAD -> {}",
            target.strip_prefix("refs/heads/").unwrap_or(target)
        ));
    }
    if let Some(rest) = s.strip_prefix("tag:") {
        let name = rest.trim();
        let name = name.strip_suffix("^{}").unwrap_or(name);
        let name = name.strip_prefix("refs/tags/").unwrap_or(name);
        return Some(format!("tag: {name}"));
    }
    if let Some(rest) = s.strip_prefix("refs/tags/") {
        return Some(format!("tag: {}", rest.strip_suffix("^{}").unwrap_or(rest)));
    }
    if let Some(short) = s.strip_prefix("refs/remotes/") {
        if short.is_empty() || short.ends_with("/HEAD") {
            return None;
        }
        return Some(format!("remote:{short}"));
    }
    if let Some(rest) = s.strip_prefix("refs/heads/") {
        return Some(rest.to_string());
    }
    if s.ends_with("/HEAD") {
        return None;
    }
    Some(s.to_string())
}

pub fn parse_log(text: &str) -> Vec<CommitNode> {
    let mut commits = Vec::new();
    for record in text.split(REC) {
        let t = record.strip_prefix('\n').unwrap_or(record);
        if t.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = t.split(SEP).collect();
        let field = |i: usize| f.get(i).copied().unwrap_or("");
        let refs_raw = field(6);
        let refs = if refs_raw.is_empty() {
            Vec::new()
        } else {
            let inner = refs_raw.trim();
            let inner = inner.strip_prefix('(').unwrap_or(inner);
            let inner = inner.strip_suffix(')').unwrap_or(inner);
            inner.split(',').filter_map(normalize_ref).collect()
        };
        commits.push(CommitNode {
            hash: field(0).to_string(),
            short_hash: field(2).to_string(),
            parents: field(1)
                .split(' ')
                .filter(|p| !p.is_empty())
                .map(String::from)
                .collect(),
            author: field(3).to_string(),
            author_email: Some(field(4).to_string()).filter(|e| !e.is_empty()),
            date: field(5).to_string(),
            subject: field(7).to_string(),
            has_body: if field(8).trim().is_empty() {
                None
            } else {
                Some(true)
            },
            refs,
            lane: 0,
        });
    }
    commits
}

/// Moves every commit below all of its children, keeping git's order everywhere else (see `orderParentsAfterChildren`).
pub fn order_parents_after_children(commits: Vec<CommitNode>) -> Vec<CommitNode> {
    let index_by_hash: HashMap<&str, usize> = commits
        .iter()
        .enumerate()
        .map(|(i, c)| (c.hash.as_str(), i))
        .collect();
    let mut pending = vec![0usize; commits.len()];
    let mut out_of_order = false;
    for (index, commit) in commits.iter().enumerate() {
        for parent in &commit.parents {
            if let Some(&pi) = index_by_hash.get(parent.as_str()) {
                pending[pi] += 1;
                if pi < index {
                    out_of_order = true;
                }
            }
        }
    }
    if !out_of_order {
        return commits;
    }
    let parent_indexes: Vec<Vec<usize>> = commits
        .iter()
        .map(|c| {
            c.parents
                .iter()
                .filter_map(|p| index_by_hash.get(p.as_str()).copied())
                .collect()
        })
        .collect();
    let mut order = Vec::with_capacity(commits.len());
    let mut placed = vec![false; commits.len()];
    let mut released: Vec<usize> = Vec::new();
    let mut scan = 0usize;
    while order.len() < commits.len() {
        let index = if !released.is_empty() {
            released.remove(0)
        } else {
            while placed[scan] || pending[scan] > 0 {
                scan += 1;
            }
            scan
        };
        placed[index] = true;
        order.push(index);
        for &pi in &parent_indexes[index] {
            pending[pi] -= 1;
            if pending[pi] > 0 || pi >= scan {
                continue;
            }
            let at = released
                .iter()
                .position(|&waiting| waiting > pi)
                .unwrap_or(released.len());
            released.insert(at, pi);
        }
    }
    let mut slots: Vec<Option<CommitNode>> = commits.into_iter().map(Some).collect();
    order
        .into_iter()
        .map(|i| slots[i].take().expect("each commit placed once"))
        .collect()
}

/// Graph lanes, newest first — a line-for-line port of `assignLanes` (`src/shared/lanes.ts`).
pub fn assign_lanes(commits: &mut [CommitNode]) {
    let present: HashSet<String> = commits.iter().map(|c| c.hash.clone()).collect();
    let mut lanes: Vec<String> = Vec::new();
    for c in commits.iter_mut() {
        let idx = match lanes.iter().position(|h| *h == c.hash) {
            Some(i) => i,
            None => {
                lanes.push(c.hash.clone());
                lanes.len() - 1
            }
        };
        c.lane = idx;
        lanes.remove(idx);
        for (i, parent) in c.parents.iter().enumerate() {
            if !present.contains(parent) {
                continue;
            }
            if !lanes.iter().any(|h| h == parent) {
                if i == 0 {
                    lanes.insert(idx, parent.clone());
                } else {
                    lanes.push(parent.clone());
                }
            }
        }
    }
}

/// Last computed log per repo (stale-while-revalidate on tab switch), MRU-bounded like the Electron `logCache`.
#[derive(Default)]
pub struct LogCache(Mutex<Vec<(String, usize, Vec<CommitNode>)>>);

const LOG_CACHE_MAX_REPOS: usize = 6;
const LOG_CACHE_MAX_COMMITS: usize = 1000;

impl LogCache {
    fn store(&self, repo: &str, limit: usize, commits: &[CommitNode]) {
        let mut entries = self.0.lock().unwrap_or_else(|p| p.into_inner());
        entries.retain(|(path, _, _)| path != repo);
        let (limit, kept) = if limit > LOG_CACHE_MAX_COMMITS {
            (
                LOG_CACHE_MAX_COMMITS,
                commits
                    .iter()
                    .take(LOG_CACHE_MAX_COMMITS)
                    .cloned()
                    .collect(),
            )
        } else {
            (limit, commits.to_vec())
        };
        entries.push((repo.to_string(), limit, kept));
        while entries.len() > LOG_CACHE_MAX_REPOS {
            entries.remove(0);
        }
    }

    pub fn get(&self, repo: &str, limit: usize) -> Option<Vec<CommitNode>> {
        let mut entries = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let pos = entries
            .iter()
            .position(|(path, cached, _)| path == repo && *cached >= limit)?;
        let entry = entries.remove(pos);
        let result = entry.2.iter().take(limit).cloned().collect();
        entries.push(entry);
        Some(result)
    }
}

async fn run_log(dir: &str, args: Vec<String>) -> Result<Vec<CommitNode>, String> {
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    Ok(order_parents_after_children(parse_log(
        &git(Path::new(dir), &refs).await?,
    )))
}

pub async fn get_log(dir: &str, limit: usize, cache: &LogCache) -> Result<Vec<CommitNode>, String> {
    let mut commits = run_log(dir, log_args(limit, 0)).await?;
    assign_lanes(&mut commits);
    cache.store(dir, limit, &commits);
    Ok(commits)
}

pub async fn get_log_page(
    dir: &str,
    offset: usize,
    limit: usize,
) -> Result<Vec<CommitNode>, String> {
    run_log(dir, log_args(limit, offset)).await
}

fn require_revision(rev: &str) -> Result<&str, String> {
    let trimmed = rev.trim();
    if trimmed.is_empty() || trimmed.contains(['\0', '\r', '\n']) {
        return Err("A branch is required".into());
    }
    Ok(trimmed)
}

pub async fn get_solo_log(
    dir: &str,
    branch: &str,
    offset: usize,
    limit: usize,
) -> Result<Vec<CommitNode>, String> {
    let rev = require_revision(branch)?;
    git(Path::new(dir), &["rev-parse", "--verify", rev]).await?;
    let mut commits = run_log(dir, solo_log_args(rev, limit, offset)).await?;
    assign_lanes(&mut commits);
    Ok(commits)
}

/// `%b` of one commit, null when empty or unreadable (`getCommitBody`).
pub async fn get_commit_body(dir: &str, hash: &str) -> Option<String> {
    let body = git(Path::new(dir), &["show", "-s", "--format=%b", hash])
        .await
        .ok()?;
    let body = body.trim();
    (!body.is_empty()).then(|| body.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commits_of(specs: &[&str]) -> Vec<CommitNode> {
        specs
            .iter()
            .map(|spec| {
                let (hash, parents) = spec.split_once(':').unwrap_or((spec, ""));
                CommitNode {
                    hash: hash.into(),
                    short_hash: hash.into(),
                    parents: parents
                        .split(',')
                        .filter(|p| !p.is_empty())
                        .map(String::from)
                        .collect(),
                    author: String::new(),
                    author_email: None,
                    date: String::new(),
                    subject: hash.into(),
                    has_body: None,
                    refs: vec![],
                    lane: 0,
                }
            })
            .collect()
    }

    fn hashes(commits: &[CommitNode]) -> Vec<&str> {
        commits.iter().map(|c| c.hash.as_str()).collect()
    }

    fn lanes(commits: &[CommitNode]) -> Vec<usize> {
        commits.iter().map(|c| c.lane).collect()
    }

    // ---- normalizeRef (tests/unit/parsers.test.ts) ----
    #[test]
    fn normalize_ref_heads_tags_remotes() {
        assert_eq!(
            normalize_ref("HEAD -> refs/heads/main").as_deref(),
            Some("HEAD -> main")
        );
        assert_eq!(
            normalize_ref("refs/heads/feature").as_deref(),
            Some("feature")
        );
        assert_eq!(
            normalize_ref("tag: refs/tags/v1.0^{}").as_deref(),
            Some("tag: v1.0")
        );
        assert_eq!(normalize_ref("refs/tags/v2").as_deref(), Some("tag: v2"));
        assert_eq!(
            normalize_ref("refs/remotes/origin/main").as_deref(),
            Some("remote:origin/main")
        );
    }

    #[test]
    fn normalize_ref_drops_remote_head_and_blanks() {
        assert_eq!(normalize_ref("refs/remotes/origin/HEAD"), None);
        assert_eq!(normalize_ref("  "), None);
    }

    // ---- parseLog ----
    #[test]
    fn parse_log_fields_parents_refs_and_body_marker() {
        let rec = |fields: [&str; 9]| fields.join("\x1f");
        let a = "a".repeat(40);
        let b = "b".repeat(40);
        let c = "c".repeat(40);
        let first = rec([
            &a,
            &b,
            "aaaaaaa",
            "Alice",
            "alice@example.com",
            "2026-01-01T00:00:00+00:00",
            " (HEAD -> main, tag: v1, refs/remotes/origin/main)",
            "feat: add notes",
            "B",
        ]);
        let second = rec([
            &c,
            "",
            "ccccccc",
            "Bob",
            "",
            "2026-01-02T00:00:00+00:00",
            "",
            "chore: root",
            " ",
        ]);
        let commits = parse_log(&format!("{first}\x1e\n{second}\x1e"));
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].hash, a);
        assert_eq!(commits[0].short_hash, "aaaaaaa");
        assert_eq!(
            commits[0].author_email.as_deref(),
            Some("alice@example.com")
        );
        assert_eq!(commits[0].parents, vec![b]);
        assert_eq!(
            commits[0].refs,
            vec!["HEAD -> main", "tag: v1", "remote:origin/main"]
        );
        assert_eq!(commits[0].has_body, Some(true));
        // The truncation marker pads empty bodies with a space — that must NOT count as a body.
        assert_eq!(commits[1].has_body, None);
        assert_eq!(commits[1].author_email, None);
        assert!(commits[1].parents.is_empty());
        assert!(commits[1].refs.is_empty());
    }

    #[test]
    fn commit_node_serializes_like_the_ts_type() {
        let mut c = commits_of(&["x"]).remove(0);
        c.has_body = Some(true);
        let json = serde_json::to_value(&c).unwrap();
        assert_eq!(json["shortHash"], "x");
        assert_eq!(json["hasBody"], true);
        assert!(json.get("authorEmail").is_none());
    }

    // ---- orderParentsAfterChildren ----
    #[test]
    fn order_keeps_an_already_ordered_window() {
        let commits = commits_of(&["d:c", "c:a,b", "b:root", "a:root", "root"]);
        assert_eq!(
            hashes(&order_parents_after_children(commits.clone())),
            hashes(&commits)
        );
    }

    #[test]
    fn order_fixes_same_second_merge() {
        let commits = commits_of(&[
            "delete:merge",
            "side:root",
            "merge:main,side",
            "root",
            "main:root",
        ]);
        assert_eq!(
            hashes(&order_parents_after_children(commits)),
            vec!["delete", "merge", "side", "main", "root"]
        );
    }

    #[test]
    fn order_fixes_skewed_clock() {
        assert_eq!(
            hashes(&order_parents_after_children(commits_of(&["b", "a:b"]))),
            vec!["a", "b"]
        );
        assert_eq!(
            hashes(&order_parents_after_children(commits_of(&[
                "a:b", "c:a", "b"
            ]))),
            vec!["c", "a", "b"]
        );
    }

    #[test]
    fn order_keeps_unrelated_and_ignores_outside_parents() {
        let commits = commits_of(&["x:outside", "p", "y:outside", "q:p", "z:outside"]);
        assert_eq!(
            hashes(&order_parents_after_children(commits)),
            vec!["x", "y", "q", "p", "z"]
        );
    }

    // ---- assignLanes (tests/unit/lanes.test.ts) ----
    #[test]
    fn lanes_linear_chain() {
        let mut c = commits_of(&["c:b", "b:a", "a"]);
        assign_lanes(&mut c);
        assert_eq!(lanes(&c), vec![0, 0, 0]);
    }

    #[test]
    fn lanes_merge_and_rejoin() {
        let mut c = commits_of(&["m:a,b", "a:c", "b:c", "c"]);
        assign_lanes(&mut c);
        assert_eq!(lanes(&c), vec![0, 0, 1, 0]);
    }

    #[test]
    fn lanes_ignore_parents_outside_page() {
        let mut c = commits_of(&["b:missing", "a"]);
        assign_lanes(&mut c);
        assert_eq!(lanes(&c), vec![0, 0]);
    }

    #[test]
    fn lanes_deterministic_for_a_repeated_run() {
        let mut first = commits_of(&["m:a,b", "a:c", "b:c", "c"]);
        let mut second = commits_of(&["m:a,b", "a:c", "b:c", "c"]);
        assign_lanes(&mut first);
        assign_lanes(&mut second);
        assert_eq!(lanes(&second), lanes(&first));
    }

    // ---- cache ----
    #[test]
    fn cache_is_mru_bounded_and_covers_smaller_limits() {
        let cache = LogCache::default();
        for i in 0..7 {
            cache.store(&format!("/r{i}"), 10, &commits_of(&["a"]));
        }
        assert!(cache.get("/r0", 10).is_none(), "oldest evicted");
        assert_eq!(cache.get("/r6", 5).map(|c| c.len()), Some(1));
        assert!(cache.get("/r6", 11).is_none(), "limit not covered");
    }
}

// ---- reflog, file history, blame (rest of history.ts) ----

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReflogEntry {
    pub index: usize,
    pub hash: String,
    pub short_hash: String,
    pub selector: String,
    pub action: String,
    pub message: String,
    pub date: String,
}

pub fn parse_reflog(text: &str) -> Vec<ReflogEntry> {
    text.split('\n')
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .enumerate()
        .map(|(index, line)| {
            let f: Vec<&str> = line.split('\x1f').collect();
            let selector = f.get(2).copied().unwrap_or("").trim();
            let date = selector
                .strip_prefix("HEAD@{")
                .and_then(|s| s.strip_suffix('}'))
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            let subject = f.get(3).copied().unwrap_or("");
            let (action, message) = match subject.find(':') {
                Some(at) => (
                    subject[..at].trim().to_string(),
                    subject[at + 1..].trim().to_string(),
                ),
                None => (subject.trim().to_string(), String::new()),
            };
            ReflogEntry {
                index,
                hash: f.first().copied().unwrap_or("").into(),
                short_hash: f.get(1).copied().unwrap_or("").into(),
                selector: format!("HEAD@{{{index}}}"),
                action,
                message,
                date,
            }
        })
        .collect()
}

pub async fn list_reflog(dir: &str, limit: Option<u32>) -> Vec<ReflogEntry> {
    let capped = limit
        .filter(|&n| n > 0)
        .unwrap_or(100)
        .clamp(1, 500)
        .to_string();
    // An unborn branch has no reflog — "nothing to recover", not an error.
    let text = git(
        Path::new(dir),
        &[
            "reflog",
            "--date=iso-strict",
            "--format=%H\x1f%h\x1f%gd\x1f%gs",
            "-n",
            &capped,
        ],
    )
    .await
    .unwrap_or_default();
    parse_reflog(&text)
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FileHistoryEntry {
    pub hash: String,
    pub short_hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub date: String,
    pub subject: String,
    pub refs: Vec<String>,
    pub lane: usize,
    pub additions: Option<u64>,
    pub deletions: Option<u64>,
}

pub fn parse_file_history(text: &str) -> Vec<FileHistoryEntry> {
    text.split('\x1e')
        .filter(|r| !r.trim().is_empty())
        .map(|record| {
            let record = record.strip_prefix('\n').unwrap_or(record);
            let mut lines = record.split('\n');
            let header: Vec<&str> = lines.next().unwrap_or("").split('\x1f').collect();
            let h = |i: usize| header.get(i).copied().unwrap_or("").to_string();
            let (mut additions, mut deletions) = (None::<u64>, None::<u64>);
            for line in lines {
                let mut parts = line.split('\t');
                let (Some(add), Some(del)) = (parts.next(), parts.next()) else {
                    continue;
                };
                if add == "-" || del == "-" {
                    continue;
                }
                let n = |s: &str| {
                    s.chars()
                        .take_while(char::is_ascii_digit)
                        .collect::<String>()
                        .parse::<u64>()
                        .unwrap_or(0)
                };
                additions = Some(additions.unwrap_or(0) + n(add));
                deletions = Some(deletions.unwrap_or(0) + n(del));
            }
            FileHistoryEntry {
                hash: h(0),
                short_hash: h(1),
                parents: vec![],
                author: h(2),
                date: h(3),
                subject: h(4),
                refs: vec![],
                lane: 0,
                additions,
                deletions,
            }
        })
        .collect()
}

pub async fn file_history(dir: &str, file: &str) -> Result<Vec<FileHistoryEntry>, String> {
    let text = git(
        Path::new(dir),
        &[
            "log",
            "--follow",
            "--numstat",
            "--pretty=format:\x1e%H\x1f%h\x1f%an\x1f%aI\x1f%s",
            "--max-count=200",
            "--",
            file,
        ],
    )
    .await?;
    Ok(parse_file_history(&text))
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BlameLine {
    pub hash: String,
    pub author: String,
    pub date: String,
    pub line_number: u32,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

fn iso_from_unix(secs: i64) -> String {
    // Civil-from-days (Howard Hinnant) — avoids pulling in a date crate for one format.
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

pub fn parse_blame(text: &str) -> Vec<BlameLine> {
    let mut result = Vec::new();
    let (mut hash, mut author, mut date, mut line_no, mut summary) = (
        String::new(),
        String::new(),
        String::new(),
        0u32,
        None::<String>,
    );
    for line in text.split('\n') {
        if let Some(content) = line.strip_prefix('\t') {
            result.push(BlameLine {
                hash: hash.clone(),
                author: author.clone(),
                date: date.clone(),
                line_number: line_no,
                content: content.into(),
                summary: summary.clone().filter(|s| !s.is_empty()),
            });
            continue;
        }
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        if key.len() == 40
            && key
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            hash = key.into();
            summary = None;
            if let Some(n) = value.split(' ').nth(1).and_then(|n| n.parse().ok()) {
                line_no = n;
            }
        } else if key == "author" {
            author = value.into();
        } else if key == "author-time" {
            date = value.parse().map(iso_from_unix).unwrap_or_default();
        } else if key == "summary" && summary.is_none() {
            summary = Some(value.into());
        } else if !key.is_empty() && key.bytes().all(|b| b.is_ascii_digit()) {
            line_no = key.parse().unwrap_or(line_no);
        }
    }
    result
}

pub async fn blame(dir: &str, file: &str, rev: Option<&str>) -> Result<Vec<BlameLine>, String> {
    let text = match rev {
        Some(at) => {
            git(
                Path::new(dir),
                &["blame", "--line-porcelain", at, "--", file],
            )
            .await?
        }
        None => git(Path::new(dir), &["blame", "--line-porcelain", "--", file]).await?,
    };
    Ok(parse_blame(&text))
}

#[cfg(test)]
mod history_tests {
    use super::*;

    #[test]
    fn reflog_rows() {
        let text = "aaa\x1fa\x1fHEAD@{2026-01-01T00:00:00+00:00}\x1fcommit: feat x\nbbb\x1fb\x1fHEAD@{2026-01-02T00:00:00+00:00}\x1fcheckout: moving from a to b\n";
        let r = parse_reflog(text);
        assert_eq!(r[0].selector, "HEAD@{0}");
        assert_eq!(
            (r[0].action.as_str(), r[0].message.as_str()),
            ("commit", "feat x")
        );
        assert_eq!(r[1].date, "2026-01-02T00:00:00+00:00");
    }

    #[test]
    fn file_history_sums_numstat_and_keeps_binary_null() {
        let text = "\x1eh1\x1fs1\x1fAda\x1f2026-01-01\x1ffirst\n\n3\t1\tf.txt\n\x1eh2\x1fs2\x1fBob\x1f2026-01-02\x1fbin\n\n-\t-\tf.bin\n";
        let h = parse_file_history(text);
        assert_eq!((h[0].additions, h[0].deletions), (Some(3), Some(1)));
        assert_eq!((h[1].additions, h[1].deletions), (None, None));
    }

    #[test]
    fn blame_porcelain_and_iso_dates() {
        let hash = "a".repeat(40);
        let text = format!(
            "{hash} 1 1 1\nauthor Ada\nauthor-time 0\nsummary first\n\tline one\n{hash} 2 2\nauthor Ada\nauthor-time 0\n\tline two\n"
        );
        let b = parse_blame(&text);
        assert_eq!(b.len(), 2);
        assert_eq!(
            (
                b[0].line_number,
                b[0].summary.as_deref(),
                b[0].date.as_str()
            ),
            (1, Some("first"), "1970-01-01T00:00:00.000Z")
        );
        assert_eq!(
            (
                b[1].line_number,
                b[1].content.as_str(),
                b[1].summary.as_deref()
            ),
            (2, "line two", None)
        );
        assert_eq!(iso_from_unix(1_767_225_600), "2026-01-01T00:00:00.000Z");
    }
}
