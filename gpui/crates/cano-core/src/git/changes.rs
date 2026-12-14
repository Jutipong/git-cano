//! Working-tree changes — the mirror of `src/main/git/changes.ts` (diff/meta/staging/discard) and the workdir half of `preview.ts`.

use std::path::Path;

use super::diff::{DiffLine, DiffMeta, WholeFile, cap_diff_lines, parse_diff};
use super::runner::{git, git_bytes};
use super::util::{
    FileContent, GitImage, MAX_SNAPSHOT_BYTES, PREVIEW_MAX_BYTES, is_binary_file, is_image,
    is_untracked, looks_binary, mime_for, raw_diff_text, read_blob_under, read_file_under,
    to_file_content, whole_file_lines,
};

pub async fn diff_meta(repo: &str, file: &str, staged: bool) -> DiffMeta {
    let image = is_image(file);
    if !staged && is_untracked(repo, file).await {
        return DiffMeta {
            binary: if image {
                false
            } else {
                is_binary_file(repo, file)
            },
            image,
        };
    }
    let mut args = vec!["diff"];
    if staged {
        args.push("--cached");
    }
    args.extend(["--numstat", "--no-color", "--", file]);
    match git(Path::new(repo), &args).await {
        Ok(numstat) => {
            let line = numstat.trim().split('\n').next().unwrap_or("");
            if line.is_empty() {
                // No changes (ALL FILES mode): probe what getDiff() will display.
                if staged {
                    let spec = format!(":{file}");
                    return match git_bytes(Path::new(repo), &["cat-file", "blob", &spec]).await {
                        Ok(buf) => DiffMeta {
                            binary: looks_binary(&buf),
                            image,
                        },
                        Err(_) => DiffMeta {
                            binary: false,
                            image,
                        },
                    };
                }
                return DiffMeta {
                    binary: is_binary_file(repo, file),
                    image,
                };
            }
            DiffMeta {
                binary: line.starts_with("-\t-\t"),
                image,
            }
        }
        Err(_) => DiffMeta {
            binary: !image,
            image,
        },
    }
}

pub async fn diff(
    repo: &str,
    file: &str,
    staged: bool,
    context: Option<u32>,
    ignore_whitespace: bool,
) -> Vec<DiffLine> {
    if !staged && is_untracked(repo, file).await {
        return match read_file_under(&Path::new(repo).join(file), MAX_SNAPSHOT_BYTES) {
            Some(read) => whole_file_lines(file, &read, WholeFile::Add),
            None => vec![DiffLine::meta(format!("diff --git a/{file} b/{file}"))],
        };
    }
    let unified = format!("--unified={}", context.unwrap_or(3));
    let args: Vec<&str> = if staged {
        vec!["diff", "--cached", &unified, "--no-color", "--", file]
    } else {
        vec!["diff", &unified, "--no-color", "--", file]
    };
    let (text, whitespace_only) = raw_diff_text(repo, &args, ignore_whitespace)
        .await
        .unwrap_or_default();
    if whitespace_only {
        return Vec::new();
    }
    if !text.trim().is_empty() || text.contains("Binary files") {
        return cap_diff_lines(parse_diff(&text, Some(file)));
    }
    // Unchanged file (ALL FILES mode): show the whole content as context.
    let read = if staged {
        read_blob_under(repo, &format!(":{file}"), MAX_SNAPSHOT_BYTES).await
    } else {
        read_file_under(&Path::new(repo).join(file), MAX_SNAPSHOT_BYTES)
    };
    read.map(|r| whole_file_lines(file, &r, WholeFile::Ctx))
        .unwrap_or_default()
}

pub async fn file_content(repo: &str, file: &str, staged: bool) -> FileContent {
    let read = if staged {
        read_blob_under(repo, &format!(":{file}"), PREVIEW_MAX_BYTES).await
    } else {
        read_file_under(&Path::new(repo).join(file), PREVIEW_MAX_BYTES)
    };
    to_file_content(read)
}

pub async fn image_version(repo: &str, file: &str, source: &str) -> Option<GitImage> {
    let data = if source == "workdir" {
        std::fs::read(Path::new(repo).join(file)).ok()?
    } else {
        let spec = if source == "index" {
            format!(":{file}")
        } else {
            format!("HEAD:{file}")
        };
        git_bytes(Path::new(repo), &["cat-file", "-p", &spec])
            .await
            .ok()?
    };
    (!data.is_empty()).then(|| GitImage {
        mime: mime_for(file),
        data,
    })
}

pub async fn stage(repo: &str, paths: &[String]) -> Result<(), String> {
    let mut args = vec!["add"];
    args.extend(paths.iter().map(String::as_str));
    git(Path::new(repo), &args).await.map(|_| ())
}

pub async fn stage_all(repo: &str) -> Result<(), String> {
    git(Path::new(repo), &["add", "-A"]).await.map(|_| ())
}

pub async fn unstage(repo: &str, paths: &[String]) -> Result<(), String> {
    let mut rm = vec!["rm", "--cached", "-r", "--ignore-unmatch", "--quiet"];
    rm.extend(paths.iter().map(String::as_str));
    git(Path::new(repo), &rm).await?;
    let mut reset = vec!["reset", "HEAD", "--"];
    reset.extend(paths.iter().map(String::as_str));
    let _ = git(Path::new(repo), &reset).await;
    Ok(())
}

pub async fn unstage_all(repo: &str) -> Result<(), String> {
    if git(Path::new(repo), &["reset", "--"]).await.is_ok() {
        return Ok(());
    }
    git(
        Path::new(repo),
        &["rm", "--cached", "-r", "--ignore-unmatch", "--quiet", "."],
    )
    .await
    .map(|_| ())
}

/// Windows caps a command line near 32k chars, so long path lists are split (`chunkDiscardPaths`).
fn chunk_paths(paths: &[String]) -> Vec<Vec<&str>> {
    const MAX_PATHS: usize = 100;
    const MAX_CHARS: usize = 20_000;
    let mut chunks = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    let mut chars = 0;
    for p in paths {
        if !current.is_empty() && (current.len() >= MAX_PATHS || chars + p.len() > MAX_CHARS) {
            chunks.push(std::mem::take(&mut current));
            chars = 0;
        }
        current.push(p);
        chars += p.len() + 1;
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

#[derive(serde::Deserialize)]
pub struct DiscardEntry {
    pub path: String,
    #[serde(default)]
    pub untracked: bool,
}

pub async fn discard(repo: &str, entries: &[DiscardEntry]) -> Result<(), String> {
    let tracked: Vec<String> = entries
        .iter()
        .filter(|e| !e.untracked)
        .map(|e| e.path.clone())
        .collect();
    let untracked: Vec<String> = entries
        .iter()
        .filter(|e| e.untracked)
        .map(|e| e.path.clone())
        .collect();
    for chunk in chunk_paths(&tracked) {
        let mut args = vec!["checkout", "--"];
        args.extend(chunk);
        git(Path::new(repo), &args).await?;
    }
    for chunk in chunk_paths(&untracked) {
        let mut args = vec!["clean", "-f", "--"];
        args.extend(chunk);
        git(Path::new(repo), &args).await?;
    }
    Ok(())
}

pub async fn discard_unstaged(repo: &str) -> Result<(), String> {
    git(Path::new(repo), &["checkout", "--", "."])
        .await
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_by_count_and_length() {
        let many: Vec<String> = (0..250).map(|i| format!("f{i}")).collect();
        assert_eq!(
            chunk_paths(&many).iter().map(Vec::len).collect::<Vec<_>>(),
            vec![100, 100, 50]
        );
        let long: Vec<String> = (0..3).map(|_| "x".repeat(15_000)).collect();
        assert_eq!(chunk_paths(&long).len(), 3);
        assert!(chunk_paths(&[]).is_empty());
    }
}
