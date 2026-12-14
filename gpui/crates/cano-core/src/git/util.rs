//! Blob/file helpers shared by the slices — the mirror of `src/main/git/util.ts`.

use std::path::{Path, PathBuf};

use serde::Serialize;

use super::diff::{DiffLine, WholeFile, text_to_diff_lines};
use super::runner::{git, git_bytes};

pub const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "svg"];
/// Whole-file views are not rendered past this size (`MAX_SNAPSHOT_BYTES`).
pub const MAX_SNAPSHOT_BYTES: u64 = 8 * 1024 * 1024;
/// Read-only previews (`PREVIEW_MAX_BYTES`).
pub const PREVIEW_MAX_BYTES: u64 = 1024 * 1024;
const BINARY_PROBE_BYTES: usize = 8000;

pub fn extension(file: &str) -> String {
    Path::new(file)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

pub fn is_image(file: &str) -> bool {
    IMAGE_EXTS.contains(&extension(file).as_str())
}

pub fn mime_for(file: &str) -> &'static str {
    match extension(file).as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

pub fn looks_binary(buf: &[u8]) -> bool {
    buf[..buf.len().min(BINARY_PROBE_BYTES)].contains(&0)
}

/// Probes only the first 8 KB of a worktree file.
pub fn is_binary_file(repo: &str, file: &str) -> bool {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(Path::new(repo).join(file)) else {
        return false;
    };
    let mut head = vec![0u8; BINARY_PROBE_BYTES];
    let n = f.read(&mut head).unwrap_or(0);
    looks_binary(&head[..n])
}

/// A read made only when the content fits the limit; `buf` is `None` when it is bigger.
pub struct SizedRead {
    pub size: u64,
    pub buf: Option<Vec<u8>>,
}

pub async fn read_blob_under(repo: &str, spec: &str, max: u64) -> Option<SizedRead> {
    let size: u64 = git(Path::new(repo), &["cat-file", "-s", spec])
        .await
        .ok()?
        .trim()
        .parse()
        .ok()?;
    if size > max {
        return Some(SizedRead { size, buf: None });
    }
    Some(SizedRead {
        size,
        buf: Some(
            git_bytes(Path::new(repo), &["cat-file", "blob", spec])
                .await
                .ok()?,
        ),
    })
}

pub fn read_file_under(path: &Path, max: u64) -> Option<SizedRead> {
    let size = std::fs::metadata(path).ok()?.len();
    if size > max {
        return Some(SizedRead { size, buf: None });
    }
    Some(SizedRead {
        size,
        buf: Some(std::fs::read(path).ok()?),
    })
}

pub async fn is_untracked(repo: &str, file: &str) -> bool {
    matches!(git(Path::new(repo), &["status", "--porcelain", "--", file]).await, Ok(out) if out.trim_start().starts_with("??"))
}

/// Runs a diff whose args end in `-- <file>`; with `ignore_whitespace` adds `--ignore-all-space` and reports whitespace-only changes.
pub async fn raw_diff_text(
    repo: &str,
    args: &[&str],
    ignore_whitespace: bool,
) -> Result<(String, bool), String> {
    let dir = Path::new(repo);
    if !ignore_whitespace {
        return Ok((git(dir, args).await?, false));
    }
    let sep = args.iter().rposition(|a| *a == "--").unwrap_or(args.len());
    let mut with_w: Vec<&str> = args[..sep].to_vec();
    with_w.push("--ignore-all-space");
    with_w.extend_from_slice(&args[sep..]);
    let text = git(dir, &with_w).await?;
    if !text.trim().is_empty() {
        return Ok((text, false));
    }
    let plain = git(dir, args).await?;
    Ok((text, !plain.trim().is_empty()))
}

/// Too-large / binary markers, else capped text rows (`wholeFileLines`).
pub fn whole_file_lines(file: &str, read: &SizedRead, kind: WholeFile) -> Vec<DiffLine> {
    let Some(buf) = &read.buf else {
        return vec![DiffLine::meta(format!(
            "File {file} is too large to display ({:.1} MB)",
            read.size as f64 / (1024.0 * 1024.0)
        ))];
    };
    if looks_binary(buf) {
        return vec![DiffLine::meta(format!("Binary file {file} not shown"))];
    }
    text_to_diff_lines(file, &String::from_utf8_lossy(buf), kind)
}

/// The real git dir — follows a `.git` pointer file of a linked worktree (`resolveGitDir`).
pub fn resolve_git_dir(repo: &str) -> PathBuf {
    let dot_git = Path::new(repo).join(".git");
    if dot_git.is_file()
        && let Ok(text) = std::fs::read_to_string(&dot_git)
        && let Some(target) = text.lines().find_map(|l| l.strip_prefix("gitdir:"))
    {
        return Path::new(repo).join(target.trim());
    }
    dot_git
}

/// `.git` when it exists, else the repo path itself (`gitDirFor`).
pub fn git_dir_for(repo: &str) -> PathBuf {
    let dot_git = Path::new(repo).join(".git");
    if dot_git.exists() {
        dot_git
    } else {
        PathBuf::from(repo)
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileContent {
    pub content: Option<String>,
    pub binary: bool,
    pub too_large: bool,
}

pub fn to_file_content(read: Option<SizedRead>) -> FileContent {
    match read {
        None => FileContent {
            content: None,
            binary: false,
            too_large: false,
        },
        Some(SizedRead { buf: None, .. }) => FileContent {
            content: None,
            binary: false,
            too_large: true,
        },
        Some(SizedRead { buf: Some(buf), .. }) if looks_binary(&buf) => FileContent {
            content: None,
            binary: true,
            too_large: false,
        },
        Some(SizedRead { buf: Some(buf), .. }) => FileContent {
            content: Some(String::from_utf8_lossy(&buf).into_owned()),
            binary: false,
            too_large: false,
        },
    }
}

/// Raw bytes + mime for image diffs. `data` is a byte array; the Tauri adapter turns it into a `Uint8Array`.
#[derive(Debug, Serialize)]
pub struct GitImage {
    pub mime: &'static str,
    pub data: Vec<u8>,
}
