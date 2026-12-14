//! Pure diff/commit parsers — the mirror of `parseDiff`, `capDiffLines`, `textToDiffLines`, `parseNumstatMap`, `parseNameStatus`,
//! `parseCommitShow` and `commitDiffMeta` in `src/main/parsers.ts` (tests ported from `tests/unit/parsers.test.ts`).

use std::collections::HashMap;

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub old_no: Option<u32>,
    pub new_no: Option<u32>,
    pub text: String,
}

impl DiffLine {
    pub fn meta(text: impl Into<String>) -> Self {
        DiffLine {
            kind: "meta",
            old_no: None,
            new_no: None,
            text: text.into(),
        }
    }
    fn hunk(text: impl Into<String>) -> Self {
        DiffLine {
            kind: "hunk",
            old_no: None,
            new_no: None,
            text: text.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct DiffMeta {
    pub binary: bool,
    pub image: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CommitFileDiff {
    pub lines: Vec<DiffLine>,
    pub meta: DiffMeta,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CommitFile {
    pub path: String,
    pub status: String,
    pub additions: u64,
    pub deletions: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CommitDetails {
    pub hash: String,
    pub message: String,
    pub author: String,
    pub email: String,
    pub date: String,
    pub parents: Vec<String>,
    pub files: Vec<CommitFile>,
}

/// Hard cap on diff rows sent to the renderer (`MAX_DIFF_LINES`).
pub const MAX_DIFF_LINES: usize = 20_000;

fn truncation_marker(hidden: usize) -> DiffLine {
    DiffLine::meta(format!(
        "… truncated — {hidden} more lines not shown (view too large)"
    ))
}

pub fn cap_diff_lines(mut lines: Vec<DiffLine>) -> Vec<DiffLine> {
    if lines.len() <= MAX_DIFF_LINES {
        return lines;
    }
    let hidden = lines.len() - MAX_DIFF_LINES;
    lines.truncate(MAX_DIFF_LINES);
    lines.push(truncation_marker(hidden));
    lines
}

#[derive(Clone, Copy, PartialEq)]
pub enum WholeFile {
    Ctx,
    Add,
}

/// Whole-file text → rows, stopping at the cap while building (`textToDiffLines`).
pub fn text_to_diff_lines(file: &str, content: &str, kind: WholeFile) -> Vec<DiffLine> {
    let mut texts: Vec<&str> = content.split('\n').collect();
    if texts.last() == Some(&"") {
        texts.pop();
    }
    let count = texts.len();
    let mut lines = match kind {
        WholeFile::Ctx => vec![
            DiffLine::meta(format!("snapshot {file}")),
            DiffLine::hunk(format!("@@ -1,{count} +1,{count} @@")),
        ],
        WholeFile::Add => vec![
            DiffLine::meta(format!("diff --git a/{file} b/{file}")),
            DiffLine::hunk(format!("@@ -0,0 +1,{count} @@")),
        ],
    };
    let shown = count.min(MAX_DIFF_LINES - lines.len());
    for (i, text) in texts.iter().take(shown).enumerate() {
        let n = (i + 1) as u32;
        lines.push(match kind {
            WholeFile::Ctx => DiffLine {
                kind: "ctx",
                old_no: Some(n),
                new_no: Some(n),
                text: format!(" {text}"),
            },
            WholeFile::Add => DiffLine {
                kind: "add",
                old_no: None,
                new_no: Some(n),
                text: format!("+{text}"),
            },
        });
    }
    if shown < count {
        lines.push(truncation_marker(count - shown));
    }
    lines
}

fn hunk_start(line: &str) -> Option<(u32, u32)> {
    // `@@ -<old>[,n] +<new>[,n] @@`
    let rest = line.strip_prefix("@@ -")?;
    let (old, rest) = rest.split_once(' ')?;
    let new = rest.strip_prefix('+')?.split(' ').next()?;
    if !rest.contains(" @@") && !rest.ends_with("@@") {
        return None;
    }
    let first = |s: &str| s.split(',').next()?.parse::<u32>().ok();
    Some((first(old)?, first(new)?))
}

pub fn parse_diff(text: &str, file: Option<&str>) -> Vec<DiffLine> {
    let mut lines = match file {
        Some(f) => vec![DiffLine::meta(format!("diff --git a/{f} b/{f}"))],
        None => Vec::new(),
    };
    let (mut old_no, mut new_no) = (0u32, 0u32);
    for line in text.split('\n') {
        if ["diff ", "index ", "--- ", "+++ ", "similarity ", "rename "]
            .iter()
            .any(|p| line.starts_with(p))
        {
            continue;
        }
        if line.starts_with("@@") {
            (old_no, new_no) = hunk_start(line).unwrap_or((0, 0));
            lines.push(DiffLine::hunk(line));
        } else if line.starts_with('+') {
            lines.push(DiffLine {
                kind: "add",
                old_no: None,
                new_no: Some(new_no),
                text: line.into(),
            });
            new_no += 1;
        } else if line.starts_with('-') {
            lines.push(DiffLine {
                kind: "del",
                old_no: Some(old_no),
                new_no: None,
                text: line.into(),
            });
            old_no += 1;
        } else if line.starts_with(' ') {
            lines.push(DiffLine {
                kind: "ctx",
                old_no: Some(old_no),
                new_no: Some(new_no),
                text: line.into(),
            });
            old_no += 1;
            new_no += 1;
        } else if line.starts_with('\\') {
            lines.push(DiffLine::meta(line));
        }
    }
    lines
}

/// `Number.parseInt(s, 10) || 0` for numstat counts.
fn leading_number(s: &str) -> u64 {
    s.trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .unwrap_or(0)
}

pub fn parse_numstat_map(text: &str) -> HashMap<String, (u64, u64)> {
    let mut map = HashMap::new();
    for line in text.split('\n') {
        if line.trim().is_empty() {
            continue;
        }
        let mut parts = line.split('\t');
        let add = parts.next().unwrap_or("");
        let del = parts.next().unwrap_or("");
        let path = parts.collect::<Vec<_>>().join("\t");
        let count = |s: &str| if s == "-" { 0 } else { leading_number(s) };
        map.insert(path, (count(add), count(del)));
    }
    map
}

pub fn parse_name_status(text: &str, stats: &HashMap<String, (u64, u64)>) -> Vec<CommitFile> {
    text.trim()
        .split('\n')
        .filter(|l| !l.is_empty())
        .map(|line| {
            let mut parts = line.split('\t');
            let status = parts.next().unwrap_or("").to_string();
            let path = parts.collect::<Vec<_>>().join("\t");
            let (additions, deletions) = stats.get(&path).copied().unwrap_or((0, 0));
            CommitFile {
                path,
                status,
                additions,
                deletions,
            }
        })
        .collect()
}

/// The single `git show -m --first-parent --no-renames --raw --numstat --format=…%x1e` of `getCommitDetails()`.
pub fn parse_commit_show(output: &str) -> CommitDetails {
    let (header, body) = match output.find('\x1e') {
        Some(at) => (&output[..at], &output[at + 1..]),
        // JS: `indexOf` = -1 → slice(0, -1) drops the last char; slice(0) keeps everything as the body.
        None => (
            output.get(..output.len().saturating_sub(1)).unwrap_or(""),
            output,
        ),
    };
    let f: Vec<&str> = header.split('\x1f').collect();
    let field = |i: usize| f.get(i).copied().unwrap_or("");
    let mut name_status = Vec::new();
    let mut numstat = Vec::new();
    for line in body.split('\n') {
        if line.starts_with(':') {
            // Keep `M\tpath` from a raw line (the text after the last space before the tab).
            let from = line.find('\t').unwrap_or(0);
            let start = line[..=from].rfind(' ').map(|i| i + 1).unwrap_or(0);
            name_status.push(&line[start..]);
        } else if !line.trim().is_empty() {
            numstat.push(line);
        }
    }
    CommitDetails {
        hash: field(0).into(),
        message: field(5).trim().into(),
        author: field(1).into(),
        email: field(2).into(),
        date: field(3).into(),
        parents: field(4)
            .split(' ')
            .filter(|p| !p.is_empty())
            .map(String::from)
            .collect(),
        files: parse_name_status(
            &name_status.join("\n"),
            &parse_numstat_map(&numstat.join("\n")),
        ),
    }
}

/// Binary/image meta of one commit file from its `git show` diff (`commitDiffMeta`).
pub fn commit_diff_meta(diff_text: &str, image: bool) -> DiffMeta {
    if diff_text
        .lines()
        .any(|l| l.starts_with("deleted file mode "))
    {
        return DiffMeta {
            binary: false,
            image: false,
        };
    }
    DiffMeta {
        binary: diff_text.lines().any(|l| l.starts_with("Binary files ")),
        image,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(text: &str) -> DiffLine {
        DiffLine {
            kind: "ctx",
            old_no: Some(1),
            new_no: Some(1),
            text: format!(" {text}"),
        }
    }

    #[test]
    fn parse_diff_hunks_and_line_numbers() {
        let text = [
            "diff --git a/f.txt b/f.txt",
            "index 1111111..2222222 100644",
            "--- a/f.txt",
            "+++ b/f.txt",
            "@@ -1,3 +1,3 @@",
            " ctx one",
            "-old line",
            "+new line",
            " ctx two",
            "\\ No newline at end of file",
        ]
        .join("\n");
        let l = parse_diff(&text, Some("f.txt"));
        assert_eq!(
            (l[0].kind, l[0].text.as_str()),
            ("meta", "diff --git a/f.txt b/f.txt")
        );
        assert_eq!((l[1].kind, l[1].text.as_str()), ("hunk", "@@ -1,3 +1,3 @@"));
        assert_eq!(
            (l[2].kind, l[2].old_no, l[2].new_no),
            ("ctx", Some(1), Some(1))
        );
        assert_eq!(
            (l[3].kind, l[3].old_no, l[3].new_no),
            ("del", Some(2), None)
        );
        assert_eq!(
            (l[4].kind, l[4].old_no, l[4].new_no),
            ("add", None, Some(2))
        );
        assert_eq!(
            (l[5].kind, l[5].old_no, l[5].new_no),
            ("ctx", Some(3), Some(3))
        );
        assert_eq!(
            (l[6].kind, l[6].text.as_str()),
            ("meta", "\\ No newline at end of file")
        );
    }

    #[test]
    fn diff_line_serializes_like_the_ts_type() {
        let json = serde_json::to_value(DiffLine::meta("x")).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "type": "meta", "oldNo": null, "newNo": null, "text": "x" })
        );
    }

    #[test]
    fn cap_keeps_short_and_truncates_long() {
        assert_eq!(cap_diff_lines(vec![ctx("a"), ctx("b")]).len(), 2);
        let capped = cap_diff_lines(
            (0..MAX_DIFF_LINES + 5)
                .map(|i| ctx(&format!("line {i}")))
                .collect(),
        );
        assert_eq!(capped.len(), MAX_DIFF_LINES + 1);
        assert_eq!(capped[MAX_DIFF_LINES].kind, "meta");
        assert!(
            capped[MAX_DIFF_LINES].text.contains("truncated")
                && capped[MAX_DIFF_LINES].text.contains("5 more lines")
        );
    }

    #[test]
    fn whole_file_snapshot_and_added() {
        assert_eq!(
            text_to_diff_lines("a.txt", "one\ntwo\n", WholeFile::Ctx),
            vec![
                DiffLine::meta("snapshot a.txt"),
                DiffLine::hunk("@@ -1,2 +1,2 @@"),
                DiffLine {
                    kind: "ctx",
                    old_no: Some(1),
                    new_no: Some(1),
                    text: " one".into()
                },
                DiffLine {
                    kind: "ctx",
                    old_no: Some(2),
                    new_no: Some(2),
                    text: " two".into()
                },
            ]
        );
        assert_eq!(
            text_to_diff_lines("b.txt", "x", WholeFile::Add),
            vec![
                DiffLine::meta("diff --git a/b.txt b/b.txt"),
                DiffLine::hunk("@@ -0,0 +1,1 @@"),
                DiffLine {
                    kind: "add",
                    old_no: None,
                    new_no: Some(1),
                    text: "+x".into()
                },
            ]
        );
    }

    #[test]
    fn whole_file_stops_at_the_cap() {
        let content = (0..MAX_DIFF_LINES + 10)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let capped = text_to_diff_lines("big.txt", &content, WholeFile::Add);
        assert_eq!(capped.len(), MAX_DIFF_LINES + 1);
        assert_eq!(
            capped[MAX_DIFF_LINES - 1].new_no,
            Some((MAX_DIFF_LINES - 2) as u32)
        );
        assert!(capped[MAX_DIFF_LINES].text.contains("12 more lines"));
    }

    #[test]
    fn numstat_and_name_status() {
        let map = parse_numstat_map("12\t3\tsrc/a.ts\n-\t-\timg.png\n1\t0\tdir/with\ttab.txt\n");
        assert_eq!(map["src/a.ts"], (12, 3));
        assert_eq!(map["img.png"], (0, 0));
        assert_eq!(map["dir/with\ttab.txt"], (1, 0));
        let stats = HashMap::from([("a.ts".to_string(), (5, 2))]);
        assert_eq!(
            parse_name_status("M\ta.ts\nA\tnew.ts\n", &stats),
            vec![
                CommitFile {
                    path: "a.ts".into(),
                    status: "M".into(),
                    additions: 5,
                    deletions: 2
                },
                CommitFile {
                    path: "new.ts".into(),
                    status: "A".into(),
                    additions: 0,
                    deletions: 0
                },
            ]
        );
    }

    fn header(fields: &[&str]) -> String {
        format!("{}\x1e", fields.join("\x1f"))
    }

    #[test]
    fn commit_show_reads_metadata_and_files() {
        let output = [
            header(&[
                "abc123",
                "Ada",
                "ada@example.com",
                "2026-01-02T03:04:05+07:00",
                "p1 p2",
                "Merge feature\n\nBody line\n",
            ]),
            String::new(),
            ":100644 100644 1111111 2222222 M\tsrc/a.ts".into(),
            ":000000 100644 0000000 3333333 A\tnew file.ts".into(),
            ":100644 000000 4444444 0000000 D\told.ts".into(),
            ":100644 100644 5555555 6666666 M\timg.png".into(),
            "12\t3\tsrc/a.ts".into(),
            "4\t0\tnew file.ts".into(),
            "0\t9\told.ts".into(),
            "-\t-\timg.png".into(),
            String::new(),
        ]
        .join("\n");
        let d = parse_commit_show(&output);
        assert_eq!(d.hash, "abc123");
        assert_eq!(d.parents, vec!["p1", "p2"]);
        assert_eq!(d.message, "Merge feature\n\nBody line");
        let files: Vec<_> = d
            .files
            .iter()
            .map(|f| (f.path.as_str(), f.status.as_str(), f.additions, f.deletions))
            .collect();
        assert_eq!(
            files,
            vec![
                ("src/a.ts", "M", 12, 3),
                ("new file.ts", "A", 4, 0),
                ("old.ts", "D", 0, 9),
                ("img.png", "M", 0, 0)
            ]
        );
    }

    #[test]
    fn commit_show_keeps_message_lookalikes_out_of_files() {
        let output = format!(
            "{}\n:100644 100644 1 2 M\treal.ts\n1\t2\treal.ts\n",
            header(&[
                "abc",
                "A",
                "a@x",
                "d",
                "",
                ":100644 fake\n1\t2\tnot-a-file\n"
            ])
        );
        let d = parse_commit_show(&output);
        assert!(d.parents.is_empty());
        assert_eq!(d.message, ":100644 fake\n1\t2\tnot-a-file");
        assert_eq!(
            d.files,
            vec![CommitFile {
                path: "real.ts".into(),
                status: "M".into(),
                additions: 1,
                deletions: 2
            }]
        );
        assert!(
            parse_commit_show(&format!(
                "{}\n",
                header(&["abc", "A", "a@x", "d", "p", "empty"])
            ))
            .files
            .is_empty()
        );
    }

    #[test]
    fn commit_diff_meta_cases() {
        let bin = "diff --git a/a.bin b/a.bin\nindex 1..2 100644\nBinary files a/a.bin and b/a.bin differ\n";
        assert_eq!(
            commit_diff_meta(bin, false),
            DiffMeta {
                binary: true,
                image: false
            }
        );
        let added = "diff --git a/i.png b/i.png\nnew file mode 100644\nindex 0..2\nBinary files /dev/null and b/i.png differ\n";
        assert_eq!(
            commit_diff_meta(added, true),
            DiffMeta {
                binary: true,
                image: true
            }
        );
        let deleted = "diff --git a/i.png b/i.png\ndeleted file mode 100644\nindex 2..0\nBinary files a/i.png and /dev/null differ\n";
        assert_eq!(
            commit_diff_meta(deleted, true),
            DiffMeta {
                binary: false,
                image: false
            }
        );
        let svg = "diff --git a/i.svg b/i.svg\nindex 1..2 100644\n--- a/i.svg\n+++ b/i.svg\n@@ -1 +1 @@\n-<svg/>\n+<svg />\n";
        assert_eq!(
            commit_diff_meta(svg, true),
            DiffMeta {
                binary: false,
                image: true
            }
        );
        let md = "diff --git a/n.md b/n.md\n@@ -1 +1 @@\n-Binary files are skipped\n+Binary files are shown\n";
        assert_eq!(
            commit_diff_meta(md, false),
            DiffMeta {
                binary: false,
                image: false
            }
        );
    }
}
