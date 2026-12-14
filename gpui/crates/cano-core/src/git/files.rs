//! Stash file views, repository file lists, `.gitignore` rules, hunk staging and markdown images — the mirror of the rest of
//! `stash.ts`, `files.ts`, `getRawPatch` / `stageHunks` in `changes.ts` and `getMarkdownImage` in `preview.ts`.

use std::path::{Component, Path};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use super::diff::{
    CommitFile, DiffLine, DiffMeta, WholeFile, cap_diff_lines, parse_diff, parse_name_status,
    parse_numstat_map,
};
use super::runner::{git, git_bytes};
use super::util::{
    FileContent, GitImage, MAX_SNAPSHOT_BYTES, PREVIEW_MAX_BYTES, is_image, looks_binary, mime_for,
    raw_diff_text, read_blob_under, resolve_git_dir, to_file_content, whole_file_lines,
};

async fn run(repo: &str, args: &[&str]) -> Result<String, String> {
    git(Path::new(repo), args).await
}

// ---- stash files (a stash is a merge commit: diff against its first parent; untracked files live in the 3rd parent) ----

pub async fn stash_files(repo: &str, hash: &str) -> Result<Vec<CommitFile>, String> {
    let parent = format!("{hash}^");
    let name_status_args = ["diff", &parent, hash, "--no-color", "--name-status", "-r"];
    let numstat_args = ["diff", &parent, hash, "--no-color", "--numstat", "-r"];
    let parents_args = ["show", "-s", "--format=%P", hash];
    let (name_status, numstat, parents) = tokio::join!(
        run(repo, &name_status_args),
        run(repo, &numstat_args),
        run(repo, &parents_args)
    );
    let mut files = parse_name_status(&name_status?, &parse_numstat_map(&numstat?));
    if parents?.split_whitespace().count() >= 3 {
        let third = format!("{hash}^3");
        let status_args = [
            "diff-tree",
            "--root",
            "--no-commit-id",
            "--name-status",
            "-r",
            &third,
        ];
        let stats_args = [
            "diff-tree",
            "--root",
            "--no-commit-id",
            "--numstat",
            "-r",
            &third,
        ];
        let (status, stats) = tokio::join!(run(repo, &status_args), run(repo, &stats_args));
        files.extend(parse_name_status(&status?, &parse_numstat_map(&stats?)));
    }
    Ok(files)
}

pub async fn stash_file_diff(
    repo: &str,
    hash: &str,
    file: &str,
    context: Option<u32>,
    ignore_whitespace: bool,
) -> Vec<DiffLine> {
    let (parent, unified) = (
        format!("{hash}^"),
        format!("--unified={}", context.unwrap_or(3)),
    );
    let args = ["diff", &parent, hash, &unified, "--no-color", "--", file];
    let (text, whitespace_only) = raw_diff_text(repo, &args, ignore_whitespace)
        .await
        .unwrap_or_default();
    if whitespace_only {
        return Vec::new();
    }
    if !text.trim().is_empty() || text.contains("Binary files") {
        return cap_diff_lines(parse_diff(&text, None));
    }
    if let Some(tracked) =
        read_blob_under(repo, &format!("{hash}:{file}"), MAX_SNAPSHOT_BYTES).await
    {
        return whole_file_lines(file, &tracked, WholeFile::Ctx);
    }
    match read_blob_under(repo, &format!("{hash}^3:{file}"), MAX_SNAPSHOT_BYTES).await {
        Some(untracked) => whole_file_lines(file, &untracked, WholeFile::Add),
        None => Vec::new(),
    }
}

async fn stash_blob(repo: &str, hash: &str, file: &str) -> Option<Vec<u8>> {
    match git_bytes(
        Path::new(repo),
        &["cat-file", "blob", &format!("{hash}:{file}")],
    )
    .await
    {
        Ok(buf) => Some(buf),
        Err(_) => git_bytes(
            Path::new(repo),
            &["cat-file", "blob", &format!("{hash}^3:{file}")],
        )
        .await
        .ok(),
    }
}

pub async fn stash_file_meta(repo: &str, hash: &str, file: &str) -> DiffMeta {
    match stash_blob(repo, hash, file).await {
        Some(buf) => DiffMeta {
            binary: looks_binary(&buf),
            image: is_image(file),
        },
        None => DiffMeta {
            binary: false,
            image: false,
        },
    }
}

pub async fn stash_image(repo: &str, hash: &str, file: &str) -> Option<GitImage> {
    let data = stash_blob(repo, hash, file)
        .await
        .filter(|d| !d.is_empty())?;
    Some(GitImage {
        mime: mime_for(file),
        data,
    })
}

pub async fn stash_file_content(repo: &str, hash: &str, file: &str) -> FileContent {
    let read = match read_blob_under(repo, &format!("{hash}:{file}"), PREVIEW_MAX_BYTES).await {
        Some(r) => Some(r),
        None => read_blob_under(repo, &format!("{hash}^3:{file}"), PREVIEW_MAX_BYTES).await,
    };
    to_file_content(read)
}

// ---- file lists / ignore rules ----

async fn nul_paths(repo: &str, args: &[&str]) -> Result<Vec<String>, String> {
    let buf = git_bytes(Path::new(repo), args).await?;
    Ok(String::from_utf8_lossy(&buf)
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(String::from)
        .collect())
}

pub async fn list_files(repo: &str, commit: Option<&str>) -> Result<Vec<String>, String> {
    match commit {
        Some(hash) => nul_paths(repo, &["ls-tree", "-r", "-z", "--name-only", hash]).await,
        None => {
            nul_paths(
                repo,
                &[
                    "ls-files",
                    "-z",
                    "--cached",
                    "--others",
                    "--exclude-standard",
                ],
            )
            .await
        }
    }
}

/// Ignored working-tree paths. A fully ignored folder is one entry ending in `/`, so `node_modules` is never listed file by file.
/// `git status` rather than `ls-files --directory`: the latter never looks inside an untracked folder that is not itself ignored, so
/// `new-pkg/debug.log` went missing. `--untracked-files=normal` overrides a `status.showUntrackedFiles=all` config, which would list
/// every file inside an ignored folder; `--no-optional-locks` keeps this read-only refresh off `index.lock` (the runner's env sets
/// `GIT_OPTIONAL_LOCKS=0` too). Mirrors `listIgnored` in `src/main/git/files.ts`.
pub async fn list_ignored(repo: &str) -> Result<Vec<String>, String> {
    let buf = git_bytes(
        Path::new(repo),
        &[
            "--no-optional-locks",
            "status",
            "--porcelain=v1",
            "-z",
            "--ignored=traditional",
            "--untracked-files=normal",
            "--no-renames",
        ],
    )
    .await?;
    Ok(String::from_utf8_lossy(&buf)
        .split('\0')
        .filter(|entry| entry.starts_with("!! "))
        .map(|entry| entry[3..].to_string())
        .collect())
}

/// Repo-relative, `/`-separated path that must stay inside the repo (`normalizeGitignorePath`). Never trims the name itself.
fn normalize_repo_path(root: &str, target: &str) -> Result<String, String> {
    if target.trim().is_empty() || target.contains(['\0', '\r', '\n']) {
        return Err("A file or directory path is required".into());
    }
    let outside = || "The path must be inside the repository".to_string();
    let joined = Path::new(root).join(target);
    let mut parts: Vec<String> = Vec::new();
    let root_depth = Path::new(root).components().count();
    for (i, component) in joined.components().enumerate() {
        if i < root_depth {
            continue;
        }
        match component {
            Component::Normal(name) => parts.push(name.to_string_lossy().into_owned()),
            Component::ParentDir => {
                parts.pop().ok_or_else(outside)?;
            }
            Component::CurDir => {}
            _ => return Err(outside()),
        }
    }
    if parts.is_empty() || !joined.starts_with(root) {
        return Err(outside());
    }
    Ok(parts.join("/"))
}

pub fn list_ignored_folder(repo: &str, folder: &str) -> Result<Vec<String>, String> {
    let relative = normalize_repo_path(repo, folder)?;
    let entries = match std::fs::read_dir(Path::new(repo).join(&relative)) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    Ok(entries
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name() != ".git")
        .map(|e| {
            let dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            format!(
                "{relative}/{}{}",
                e.file_name().to_string_lossy(),
                if dir { "/" } else { "" }
            )
        })
        .collect())
}

#[derive(Debug, Serialize, PartialEq)]
pub struct IgnoreSource {
    pub source: String,
    pub line: u32,
    pub pattern: String,
}

/// One `check-ignore -v` line: `<source>:<line>:<pattern>\t<path>` (the source is matched lazily so a drive colon stays in it).
pub fn parse_check_ignore(text: &str) -> Option<IgnoreSource> {
    let (head, _) = text.split_once('\t')?;
    let bytes: Vec<(usize, char)> = head.char_indices().collect();
    for (i, &(at, c)) in bytes.iter().enumerate() {
        if c != ':' || i == 0 {
            continue;
        }
        let rest = &head[at + 1..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if !digits.is_empty() && rest[digits.len()..].starts_with(':') {
            return Some(IgnoreSource {
                source: head[..at].to_string(),
                line: digits.parse().ok()?,
                pattern: rest[digits.len() + 1..].to_string(),
            });
        }
    }
    None
}

pub async fn ignore_source(repo: &str, file: &str) -> Result<Option<IgnoreSource>, String> {
    Ok(parse_check_ignore(
        &run(
            repo,
            &[
                "-c",
                "core.quotepath=false",
                "check-ignore",
                "-v",
                "--",
                file,
            ],
        )
        .await?,
    ))
}

/// Escapes gitignore glob metacharacters so a path is a literal rule (`escapeGitignorePath`).
pub fn escape_gitignore_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for c in path.chars() {
        if matches!(c, '\\' | '*' | '?' | '[' | ']') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[derive(Debug, Serialize, PartialEq)]
pub struct IgnoreRuleResult {
    pub rule: String,
    pub added: bool,
}

pub async fn add_ignore_rule(repo: &str, raw: &str) -> Result<IgnoreRuleResult, String> {
    if raw.trim().is_empty() || raw.contains(['\0', '\r', '\n']) {
        return Err("A gitignore rule is required".into());
    }
    let root = run(repo, &["rev-parse", "--show-toplevel"])
        .await?
        .trim()
        .to_string();
    let rule = if raw.starts_with("*.") {
        let ext = raw.strip_prefix('*').unwrap_or(raw);
        if !(ext.starts_with('.') && ext.len() > 1 && !ext.contains('/')) {
            return Err("Enter an extension such as .log".into());
        }
        format!("*{}", escape_gitignore_path(ext))
    } else if let Some(dir) = raw.strip_suffix('/') {
        format!(
            "/{}/",
            escape_gitignore_path(&normalize_repo_path(&root, dir)?)
        )
    } else {
        format!(
            "/{}",
            escape_gitignore_path(&normalize_repo_path(
                &root,
                raw.strip_prefix('/').unwrap_or(raw)
            )?)
        )
    };
    let file = Path::new(&root).join(".gitignore");
    let existing = match std::fs::read(&file) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    if existing
        .split('\n')
        .map(|l| l.trim_end_matches('\r').trim())
        .any(|l| l == rule)
    {
        return Ok(IgnoreRuleResult { rule, added: false });
    }
    let eol = if existing.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let prefix = if existing.is_empty() || existing.ends_with('\n') {
        ""
    } else {
        eol
    };
    // Append only: rewriting decoded text would corrupt existing non-UTF-8 lines.
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)
        .map_err(|e| e.to_string())?;
    write!(f, "{prefix}{rule}{eol}").map_err(|e| e.to_string())?;
    Ok(IgnoreRuleResult { rule, added: true })
}

// ---- hunk staging ----

pub async fn raw_patch(repo: &str, file: &str, staged: bool) -> String {
    let mut args = vec!["diff"];
    if staged {
        args.push("--cached");
    }
    args.extend(["--no-color", "--no-ext-diff", "--", file]);
    run(repo, &args).await.unwrap_or_default()
}

/// Builds a patch with only the chosen hunks (file header + hunks, in order).
pub fn select_hunks(raw: &str, hunk_indexes: &[i64]) -> Result<String, String> {
    if raw.trim().is_empty() {
        return Err("No changes found".into());
    }
    let lines: Vec<&str> = raw.split('\n').collect();
    let starts: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.starts_with("@@"))
        .map(|(i, _)| i)
        .collect();
    if starts.is_empty() {
        return Err("No hunks in this diff".into());
    }
    let mut chosen: Vec<usize> = hunk_indexes
        .iter()
        .filter(|&&i| i >= 0 && (i as usize) < starts.len())
        .map(|&i| i as usize)
        .collect();
    chosen.sort_unstable();
    if chosen.is_empty() {
        return Err("No hunks selected".into());
    }
    let mut out: Vec<&str> = lines[..starts[0]].to_vec();
    for i in chosen {
        let end = starts.get(i + 1).copied().unwrap_or(lines.len());
        out.extend_from_slice(&lines[starts[i]..end]);
    }
    Ok(out.join("\n"))
}

pub async fn stage_hunks(
    repo: &str,
    file: &str,
    staged_view: bool,
    hunks: &[i64],
    reverse: bool,
) -> Result<(), String> {
    let patch = select_hunks(&raw_patch(repo, file, staged_view).await, hunks)?;
    if patch.trim().is_empty() {
        return Err("Empty patch".into());
    }
    // Lives in the repo's own git dir (linked worktrees included). The counter keeps concurrent calls from sharing a file.
    static PATCH_SEQ: AtomicU64 = AtomicU64::new(0);
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let tmp = resolve_git_dir(repo).join(format!(
        "git-cano-patch-{millis}-{}.patch",
        PATCH_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(
        &tmp,
        if patch.ends_with('\n') {
            patch
        } else {
            patch + "\n"
        },
    )
    .map_err(|e| e.to_string())?;
    let tmp_str = tmp.to_string_lossy().into_owned();
    let mut args = vec!["apply", "--whitespace=nowarn", "--cached"];
    if reverse {
        args.push("--reverse");
    }
    args.push(&tmp_str);
    let result = run(repo, &args).await;
    let _ = std::fs::remove_file(&tmp);
    result
        .map(|_| ())
        .map_err(|e| e.chars().take(300).collect())
}

// ---- markdown images ----

const MARKDOWN_IMAGE_MAX_BYTES: usize = 8 * 1024 * 1024;

fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Repo-relative path of an image a markdown file references, or `None` for remote/inline/escaping sources
/// (`resolveMarkdownImagePath` in `src/shared/markdownImages.ts`).
pub fn resolve_markdown_image_path(md_file: &str, src: &str) -> Option<String> {
    let trimmed = src.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('#')
        || trimmed.starts_with("//")
        || trimmed.contains('\0')
    {
        return None;
    }
    // Any URL scheme (data:, blob:, http:, file:…) stays with the browser.
    if let Some(colon) = trimmed.find(':') {
        let scheme = &trimmed[..colon];
        if scheme
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
        {
            return None;
        }
    }
    let without_suffix = trimmed.split(['?', '#']).next().unwrap_or("").trim();
    if without_suffix.is_empty() {
        return None;
    }
    let decoded = percent_decode(without_suffix).unwrap_or_else(|| without_suffix.to_string());
    if decoded.is_empty() || decoded.contains('\0') || decoded.contains('\\') {
        return None;
    }
    let mut chars = decoded.chars();
    if let (Some(a), Some(':')) = (chars.next(), chars.next())
        && a.is_ascii_alphabetic()
    {
        return None;
    }
    let base = md_file.rfind('/').map(|i| &md_file[..i]).unwrap_or("");
    let joined = match decoded.strip_prefix('/') {
        Some(rooted) => rooted.to_string(),
        None if !base.is_empty() => format!("{base}/{decoded}"),
        None => decoded,
    };
    let mut stack: Vec<&str> = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                stack.pop()?;
            }
            other => stack.push(other),
        }
    }
    (!stack.is_empty()).then(|| stack.join("/"))
}

pub async fn markdown_image(
    repo: &str,
    md_file: &str,
    src: &str,
    commit: Option<&str>,
    stash: Option<&str>,
) -> Option<GitImage> {
    let target = resolve_markdown_image_path(md_file, src)?;
    let data = if let Some(stash) = stash {
        stash_blob(repo, stash, &target).await
    } else if let Some(commit) = commit {
        git_bytes(
            Path::new(repo),
            &["cat-file", "blob", &format!("{commit}:{target}")],
        )
        .await
        .ok()
    } else {
        std::fs::read(Path::new(repo).join(&target)).ok()
    }?;
    (!data.is_empty() && data.len() <= MARKDOWN_IMAGE_MAX_BYTES).then(|| GitImage {
        mime: mime_for(&target),
        data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_ignore_lines() {
        assert_eq!(
            parse_check_ignore(".gitignore:3:*.log\tdebug.log\n"),
            Some(IgnoreSource {
                source: ".gitignore".into(),
                line: 3,
                pattern: "*.log".into()
            })
        );
        assert_eq!(
            parse_check_ignore("C:/Users/x/.gitignore_global:12:build/\tbuild/")
                .unwrap()
                .source,
            "C:/Users/x/.gitignore_global"
        );
        assert_eq!(parse_check_ignore(""), None);
    }

    #[test]
    fn gitignore_escaping() {
        assert_eq!(escape_gitignore_path("src/a.ts"), "src/a.ts");
        assert_eq!(
            escape_gitignore_path("photos[1]/*?.png"),
            "photos\\[1\\]/\\*\\?.png"
        );
    }

    #[test]
    fn repo_paths_stay_inside() {
        assert_eq!(normalize_repo_path("/r", "a/b").unwrap(), "a/b");
        assert_eq!(normalize_repo_path("/r", "a/../b").unwrap(), "b");
        assert!(normalize_repo_path("/r", "../x").is_err());
        assert!(normalize_repo_path("/r", "").is_err());
        assert_eq!(normalize_repo_path("/r", " lead").unwrap(), " lead");
    }

    #[test]
    fn hunk_selection() {
        let raw =
            "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1 +1 @@\n-a\n+b\n@@ -5 +5 @@\n-c\n+d\n";
        let one = select_hunks(raw, &[1]).unwrap();
        assert!(
            one.contains("@@ -5 +5 @@")
                && !one.contains("@@ -1 +1 @@")
                && one.starts_with("diff --git")
        );
        assert_eq!(select_hunks(raw, &[9]).unwrap_err(), "No hunks selected");
        assert_eq!(select_hunks("", &[0]).unwrap_err(), "No changes found");
    }

    #[test]
    fn markdown_image_paths() {
        assert_eq!(
            resolve_markdown_image_path("docs/a.md", "img/x.png").as_deref(),
            Some("docs/img/x.png")
        );
        assert_eq!(
            resolve_markdown_image_path("docs/a.md", "../logo%20big.png").as_deref(),
            Some("logo big.png")
        );
        assert_eq!(
            resolve_markdown_image_path("docs/a.md", "/root.png?v=1").as_deref(),
            Some("root.png")
        );
        for src in [
            "https://x/y.png",
            "data:image/png;base64,x",
            "//cdn/x.png",
            "../../escape.png",
            "#anchor",
            "C:/x.png",
            "a\\b.png",
        ] {
            assert_eq!(resolve_markdown_image_path("docs/a.md", src), None, "{src}");
        }
    }
}
