//! `git status` — the mirror of `getStatusFor()` in `src/main/git/repo.ts`, including simple-git's porcelain parsing quirks.

use std::cmp::Ordering;
use std::path::Path;

use serde::Serialize;

use super::runner::git;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FileEntry {
    pub path: String,
    pub staged: String,
    pub unstaged: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RepoStatus {
    pub path: String,
    pub name: String,
    pub branch: String,
    pub tracking: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub files: Vec<FileEntry>,
}

/// What simple-git's `StatusSummary` exposes and the app reads.
#[derive(Debug, Default, PartialEq)]
pub struct ParsedStatus {
    pub current: Option<String>,
    pub tracking: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    /// `(path, index, working_dir)` — renames carry the new path.
    pub files: Vec<(String, char, char)>,
}

/// `## <branch>[...<upstream>] [ahead N, behind M]` — same regexes as simple-git's `##` line parser.
fn parse_branch_line(line: &str, out: &mut ParsedStatus) {
    let number_after = |key: &str| -> u32 {
        line.find(key)
            .map(|at| {
                line[at + key.len()..]
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect::<String>()
            })
            .and_then(|digits| digits.parse().ok())
            .unwrap_or(0)
    };
    out.ahead = number_after("ahead ");
    out.behind = number_after("behind ");
    // current: everything up to `...`, whitespace or the end.
    let end = [line.find("..."), line.find(char::is_whitespace)]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(line.len());
    out.current = Some(line[..end].to_string()).filter(|s| !s.is_empty());
    // tracking: non-space run after `...`.
    out.tracking = line
        .find("...")
        .map(|at| {
            line[at + 3..]
                .chars()
                .take_while(|c| !c.is_whitespace())
                .collect::<String>()
        })
        .filter(|s| !s.is_empty());
    // "No commits yet on main" / "Initial commit on main": the branch is the word after " on ".
    if let Some(at) = line.find(" on ") {
        let rest = &line[at + 4..];
        let name: String = rest.chars().take_while(|c| !c.is_whitespace()).collect();
        let name = name.split("...").next().unwrap_or("").to_string();
        if !name.is_empty() {
            out.current = Some(name);
        }
    }
}

/// Parses `git status --porcelain -b -u --null` output.
pub fn parse_status(text: &str) -> ParsedStatus {
    let mut out = ParsedStatus::default();
    let mut records = text.split('\0');
    while let Some(record) = records.next() {
        if record.trim().is_empty() {
            continue;
        }
        if let Some(rest) = record.strip_prefix("## ") {
            parse_branch_line(rest, &mut out);
            continue;
        }
        let mut chars = record.chars();
        let (Some(x), Some(y)) = (chars.next(), chars.next()) else {
            continue;
        };
        let path = record.get(3..).unwrap_or("").to_string();
        // Renames/copies are followed by the original path as its own NUL-terminated record.
        if x == 'R' || x == 'C' {
            records.next();
        }
        if x == '!' && y == '!' {
            continue;
        }
        out.files.push((path, x, y));
    }
    out
}

/// Approximates `Intl.Collator().compare` (the Electron sort) closely enough for file lists: punctuation, then digits, then letters;
/// letters compare case-insensitively first, lowercase before uppercase on a tie.
pub fn collate(a: &str, b: &str) -> Ordering {
    fn class(c: char) -> u8 {
        if c.is_alphabetic() {
            2
        } else if c.is_numeric() {
            1
        } else {
            0
        }
    }
    let primary = a
        .chars()
        .map(|c| (class(c), c.to_lowercase().next().unwrap_or(c)))
        .cmp(
            b.chars()
                .map(|c| (class(c), c.to_lowercase().next().unwrap_or(c))),
        );
    primary
        .then_with(|| {
            a.chars()
                .map(|c| c.is_uppercase())
                .cmp(b.chars().map(|c| c.is_uppercase()))
        })
        .then_with(|| a.cmp(b))
}

pub fn to_repo_status(dir: &str, parsed: ParsedStatus) -> RepoStatus {
    let mut files: Vec<FileEntry> = parsed
        .files
        .into_iter()
        .map(|(path, index, working)| FileEntry {
            path,
            staged: if index == '?' {
                "A".into()
            } else {
                index.to_string()
            },
            unstaged: working.to_string(),
        })
        .collect();
    let rank = |f: &FileEntry| {
        if f.staged != " " && !f.staged.is_empty() {
            0
        } else if f.unstaged == "?" {
            2
        } else {
            1
        }
    };
    files.sort_by(|a, b| {
        rank(a)
            .cmp(&rank(b))
            .then_with(|| collate(&a.path, &b.path))
    });
    RepoStatus {
        path: dir.to_string(),
        name: Path::new(dir)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        branch: parsed.current.unwrap_or_else(|| "HEAD (detached)".into()),
        tracking: parsed.tracking,
        ahead: parsed.ahead,
        behind: parsed.behind,
        files,
    }
}

pub async fn status_for(dir: &str) -> Result<RepoStatus, String> {
    let text = git(
        Path::new(dir),
        &["status", "--porcelain", "-b", "-u", "--null"],
    )
    .await?;
    Ok(to_repo_status(dir, parse_status(&text)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_branch_tracking_and_counts() {
        let s = parse_status("## main...origin/main [ahead 2, behind 3]\0");
        assert_eq!(s.current.as_deref(), Some("main"));
        assert_eq!(s.tracking.as_deref(), Some("origin/main"));
        assert_eq!((s.ahead, s.behind), (2, 3));
    }

    #[test]
    fn parses_unborn_and_detached_heads() {
        assert_eq!(
            parse_status("## No commits yet on main\0")
                .current
                .as_deref(),
            Some("main")
        );
        let detached = parse_status("## HEAD (no branch)\0");
        assert_eq!(detached.current.as_deref(), Some("HEAD"));
        assert_eq!(detached.tracking, None);
    }

    #[test]
    fn parses_entries_renames_and_skips_ignored() {
        let s = parse_status(
            "## main\0 M a.txt\0R  new.txt\0old.txt\0?? u.txt\0!! ignored\0MM both.txt\0",
        );
        assert_eq!(
            s.files,
            vec![
                ("a.txt".into(), ' ', 'M'),
                ("new.txt".into(), 'R', ' '),
                ("u.txt".into(), '?', '?'),
                ("both.txt".into(), 'M', 'M'),
            ]
        );
    }

    #[test]
    fn repo_status_maps_untracked_and_sorts_staged_first() {
        // Same as the Electron build: an untracked file's index `?` becomes staged "A", which also ranks it with the staged group.
        let status = to_repo_status(
            "/x/repo",
            parse_status("## main\0?? b.txt\0 M c.txt\0A  a.txt\0"),
        );
        assert_eq!(status.name, "repo");
        let order: Vec<_> = status
            .files
            .iter()
            .map(|f| (f.path.as_str(), f.staged.as_str(), f.unstaged.as_str()))
            .collect();
        assert_eq!(
            order,
            vec![
                ("a.txt", "A", " "),
                ("b.txt", "A", "?"),
                ("c.txt", " ", "M")
            ]
        );
    }

    #[test]
    fn collate_is_case_insensitive_with_lowercase_first() {
        let mut names = vec!["b.txt", "B.txt", "a.txt", "_x", "1.txt", "A.txt"];
        names.sort_by(|a, b| collate(a, b));
        assert_eq!(
            names,
            vec!["_x", "1.txt", "a.txt", "A.txt", "b.txt", "B.txt"]
        );
    }
}
