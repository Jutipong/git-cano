//! Network + remote config — the mirror of `src/main/git/remotes.ts`, the network half of `tags.ts` / `branches.ts`
//! (`deleteRemoteBranch`) and `repo:clone`. Credentials (`auth::auth_git_env`) are layered over `base_env()` for these commands only.

use std::path::Path;

use serde::Serialize;

use super::runner::{git, git_with_env};
use crate::logger::mask_url;

pub type AuthEnv = Vec<(String, String)>;

fn env_refs(auth: &AuthEnv) -> Vec<(&str, &str)> {
    auth.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect()
}

async fn net(repo: &str, args: &[&str], auth: &AuthEnv) -> Result<String, String> {
    git_with_env(Path::new(repo), args, &env_refs(auth)).await
}

/// simple-git's `push()` always appends `--verbose --porcelain`.
async fn push_raw(repo: &str, args: &[&str], auth: &AuthEnv) -> Result<String, String> {
    let mut full = vec!["push"];
    full.extend(args.iter().filter(|a| **a != "-v"));
    full.extend(["--verbose", "--porcelain"]);
    net(repo, &full, auth).await
}

pub async fn fetch_all(repo: &str, auth: &AuthEnv) -> Result<String, String> {
    net(
        repo,
        &["fetch", "--all", "--tags", "--force", "--prune"],
        auth,
    )
    .await?;
    Ok("Fetch completed".into())
}

/// `--force-with-lease` expecting the remote-tracking ref; the live tip only covers "never fetched" / "gone on the remote".
async fn force_lease_flags(repo: &str, remote: &str, branch: &str, auth: &AuthEnv) -> String {
    let reference = format!("refs/heads/{branch}");
    let live: Option<String> = net(repo, &["ls-remote", remote, &reference], auth)
        .await
        .ok()
        .map(|out| out.split_whitespace().next().unwrap_or("").to_string());
    let tracking = git(
        Path::new(repo),
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/remotes/{remote}/{branch}"),
        ],
    )
    .await
    .map(|o| o.trim().to_string())
    .unwrap_or_default();
    let mut expected = live.clone().unwrap_or_default();
    if live.as_deref() != Some("") && !tracking.is_empty() {
        expected = tracking;
    }
    format!("--force-with-lease={reference}:{expected}")
}

fn lease_error(message: String, branch: &str) -> String {
    if !message.contains("(stale info)") {
        return message;
    }
    format!(
        "error: Could not force push \"{branch}\": the remote branch has commits you have not fetched. Fetch, review them, and try again.\n\n{message}"
    )
}

/// Checked-out branch + upstream from one `for-each-ref` (keeps a `[gone]` upstream, unlike `rev-parse @{upstream}`).
async fn head_branch(repo: &str) -> Option<(String, String)> {
    let out = git(
        Path::new(repo),
        &[
            "for-each-ref",
            "--format=%(HEAD)%00%(refname:lstrip=2)%00%(upstream:lstrip=2)",
            "refs/heads",
        ],
    )
    .await
    .ok()?;
    out.split('\n').find_map(|line| {
        let mut f = line.split('\0');
        let (head, branch, upstream) = (f.next()?, f.next()?, f.next().unwrap_or(""));
        (head == "*" && !branch.is_empty()).then(|| (branch.to_string(), upstream.to_string()))
    })
}

async fn current_branch(repo: &str) -> String {
    git(
        Path::new(repo),
        &["symbolic-ref", "--quiet", "--short", "HEAD"],
    )
    .await
    .map(|o| o.trim().to_string())
    .unwrap_or_default()
}

fn split_upstream<'a>(upstream: &'a str, fallback_branch: &'a str) -> (&'a str, &'a str) {
    match upstream.find('/') {
        Some(slash) if slash > 0 => (&upstream[..slash], &upstream[slash + 1..]),
        _ => ("origin", fallback_branch),
    }
}

pub async fn push(repo: &str, force: bool, auth: &AuthEnv) -> Result<String, String> {
    let (branch, tracking) = match head_branch(repo).await {
        Some(h) => h,
        None => (current_branch(repo).await, String::new()),
    };
    if branch.is_empty() {
        return Err("Cannot push a detached HEAD — create a branch first".into());
    }
    let result = if !tracking.is_empty() {
        let (remote, remote_branch) = split_upstream(&tracking, &branch);
        let lease = if force {
            Some(force_lease_flags(repo, remote, remote_branch, auth).await)
        } else {
            None
        };
        push_raw(
            repo,
            &lease.iter().map(String::as_str).collect::<Vec<_>>(),
            auth,
        )
        .await
    } else {
        let lease = if force {
            Some(force_lease_flags(repo, "origin", &branch, auth).await)
        } else {
            None
        };
        let reference = format!("refs/heads/{branch}");
        let mut args = vec!["--set-upstream", "origin", reference.as_str()];
        args.extend(lease.iter().map(String::as_str));
        push_raw(repo, &args, auth).await
    };
    result.map_err(|e| lease_error(e, &branch))?;
    Ok(if force {
        "Force-pushed successfully"
    } else {
        "Pushed successfully"
    }
    .into())
}

/// `PullSummary.summary.changes` — the file count from git's "N files changed, X insertions(+), Y deletions(-)" line.
fn pull_changes(stdout: &str) -> u64 {
    stdout
        .lines()
        .find(|l| l.contains("changed") && (l.contains("(+)") || l.contains("(-)")))
        .and_then(|l| l.split_whitespace().next()?.parse().ok())
        .unwrap_or(0)
}

pub async fn pull(repo: &str, rebase: bool, auth: &AuthEnv) -> Result<String, String> {
    let out = net(
        repo,
        &["pull", if rebase { "--rebase" } else { "--no-rebase" }],
        auth,
    )
    .await?;
    Ok(format!("Pulled ({} changes)", pull_changes(&out)))
}

async fn upstream_of(repo: &str, name: &str) -> String {
    git(
        Path::new(repo),
        &[
            "rev-parse",
            "--abbrev-ref",
            "--symbolic-full-name",
            &format!("{name}@{{upstream}}"),
        ],
    )
    .await
    .map(|o| o.trim().to_string())
    .unwrap_or_default()
}

pub async fn push_branch(
    repo: &str,
    name: &str,
    force: bool,
    auth: &AuthEnv,
) -> Result<String, String> {
    let upstream = upstream_of(repo, name).await;
    if !upstream.is_empty() {
        let (remote, remote_branch) = split_upstream(&upstream, name);
        let lease = if force {
            Some(force_lease_flags(repo, remote, remote_branch, auth).await)
        } else {
            None
        };
        let refspec = format!("refs/heads/{name}:refs/heads/{remote_branch}");
        let mut args = vec![remote, refspec.as_str()];
        args.extend(lease.iter().map(String::as_str));
        push_raw(repo, &args, auth)
            .await
            .map_err(|e| lease_error(e, name))?;
    } else {
        let lease = if force {
            Some(force_lease_flags(repo, "origin", name, auth).await)
        } else {
            None
        };
        let reference = format!("refs/heads/{name}");
        let mut args = vec!["--set-upstream", "origin", reference.as_str()];
        args.extend(lease.iter().map(String::as_str));
        push_raw(repo, &args, auth)
            .await
            .map_err(|e| lease_error(e, name))?;
    }
    Ok(if force {
        format!("{name} force-pushed")
    } else {
        format!("{name} pushed")
    })
}

pub async fn pull_branch(repo: &str, name: &str, auth: &AuthEnv) -> Result<String, String> {
    if current_branch(repo).await == name {
        let out = net(repo, &["pull", "--no-rebase"], auth).await?;
        return Ok(format!("Pulled ({} changes)", pull_changes(&out)));
    }
    let upstream = upstream_of(repo, name).await;
    if upstream.is_empty() {
        return Err(format!("\"{name}\" has no upstream; can't pull"));
    }
    let Some(slash) = upstream.find('/').filter(|&s| s > 0) else {
        return Err(format!("Invalid upstream for \"{name}\": {upstream}"));
    };
    net(
        repo,
        &["fetch", &upstream[..slash], &upstream[slash + 1..]],
        auth,
    )
    .await?;
    let dir = Path::new(repo);
    let local = format!("refs/heads/{name}");
    let old_tip = git(dir, &["rev-parse", &local]).await?.trim().to_string();
    let fetched = git(dir, &["rev-parse", "FETCH_HEAD"])
        .await?
        .trim()
        .to_string();
    let base = git(dir, &["merge-base", &local, "FETCH_HEAD"])
        .await?
        .trim()
        .to_string();
    if fetched == old_tip || base == fetched {
        return Ok(format!("{name} already up to date"));
    }
    if base == old_tip {
        git(dir, &["update-ref", &local, "FETCH_HEAD", &old_tip]).await?;
        return Ok(format!("Pulled {name} (fast-forwarded)"));
    }
    Err(format!(
        "\"{name}\" diverged from its upstream; refusing to fast-forward"
    ))
}

pub async fn delete_remote_branch(
    repo: &str,
    reference: &str,
    auth: &AuthEnv,
) -> Result<String, String> {
    let trimmed = reference.strip_prefix("remotes/").unwrap_or(reference);
    let (remote, branch) = trimmed.split_once('/').unwrap_or((trimmed, ""));
    if remote.is_empty() || branch.is_empty() {
        return Err(format!("Invalid remote branch reference: {reference}"));
    }
    push_raw(repo, &[remote, &format!(":refs/heads/{branch}")], auth).await?;
    Ok(format!("Remote branch {branch} deleted"))
}

pub async fn push_tag(repo: &str, name: &str, auth: &AuthEnv) -> Result<String, String> {
    push_raw(
        repo,
        &["origin", &format!("refs/tags/{}", name.trim())],
        auth,
    )
    .await?;
    Ok(format!("Tag {} pushed", name.trim()))
}

pub async fn remote_tags(repo: &str, auth: &AuthEnv) -> Vec<String> {
    let Ok(out) = net(repo, &["ls-remote", "--tags", "origin"], auth).await else {
        return Vec::new();
    };
    let mut names: Vec<String> = Vec::new();
    for line in out.split('\n') {
        let Some(name) = line
            .split('\t')
            .nth(1)
            .and_then(|r| r.strip_prefix("refs/tags/"))
        else {
            continue;
        };
        let name = name.strip_suffix("^{}").unwrap_or(name).to_string();
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

pub async fn delete_remote_tag(repo: &str, name: &str, auth: &AuthEnv) -> Result<String, String> {
    push_raw(
        repo,
        &["origin", &format!(":refs/tags/{}", name.trim())],
        auth,
    )
    .await?;
    Ok(format!("Remote tag {} deleted", name.trim()))
}

#[derive(Debug, Serialize, PartialEq)]
pub struct RemoteInfo {
    pub name: String,
    pub url: String,
}

/// `git remote -v` → one entry per remote (fetch URL, else push URL) — simple-git's `getRemotes(true)`.
pub fn parse_remotes(text: &str) -> Vec<RemoteInfo> {
    let mut out: Vec<(String, String, String)> = Vec::new();
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let (Some(name), Some(url)) = (parts.next(), parts.next()) else {
            continue;
        };
        let kind = parts.next().unwrap_or("");
        let entry = match out.iter_mut().find(|(n, _, _)| n == name) {
            Some(e) => e,
            None => {
                out.push((name.into(), String::new(), String::new()));
                out.last_mut().expect("just pushed")
            }
        };
        if kind.contains("fetch") {
            entry.1 = url.into();
        } else {
            entry.2 = url.into();
        }
    }
    out.into_iter()
        .map(|(name, fetch, push)| RemoteInfo {
            name,
            url: if fetch.is_empty() { push } else { fetch },
        })
        .collect()
}

pub async fn list_remotes(repo: &str) -> Result<Vec<RemoteInfo>, String> {
    Ok(parse_remotes(
        &git(Path::new(repo), &["remote", "-v"]).await?,
    ))
}

pub fn ssh_host_from_url(url: &str) -> Option<String> {
    let u = url.trim();
    if u.is_empty() {
        return None;
    }
    if let Some(rest) = u.strip_prefix("ssh://") {
        let authority = rest.split('/').next()?;
        let host = authority.rsplit('@').next()?.split(':').next()?;
        return (!host.is_empty()).then(|| host.to_string());
    }
    // scp-like `git@host:path`
    let before_colon = u.split_once(':')?.0;
    let host = before_colon
        .rsplit_once('@')
        .map(|(_, h)| h)
        .unwrap_or(before_colon);
    let valid = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
    let scheme = ["http", "https", "git", "ssh", "file"]
        .iter()
        .any(|s| s.eq_ignore_ascii_case(host));
    (valid && !scheme && !before_colon.contains(char::is_whitespace)).then(|| host.to_string())
}

/// Host for SSH key tests: the active repo's first SSH remote, else GitHub.
pub async fn ssh_test_host(repo: Option<&str>) -> String {
    if let Some(repo) = repo
        && let Ok(remotes) = list_remotes(repo).await
        && let Some(host) = remotes.iter().find_map(|r| ssh_host_from_url(&r.url))
    {
        return host;
    }
    "github.com".into()
}

pub async fn add_remote(repo: &str, name: &str, url: &str) -> Result<(), String> {
    if name.trim().is_empty() || url.trim().is_empty() {
        return Err("Name and URL are required".into());
    }
    git(Path::new(repo), &["remote", "add", name.trim(), url.trim()])
        .await
        .map(|_| ())
}

pub async fn set_remote_url(repo: &str, name: &str, url: &str) -> Result<(), String> {
    if url.trim().is_empty() {
        return Err("URL is required".into());
    }
    git(Path::new(repo), &["remote", "set-url", name, url.trim()])
        .await
        .map(|_| ())
}

#[derive(Debug, Serialize)]
pub struct RemoteTestResult {
    pub ok: bool,
    pub message: String,
}

pub async fn test_remote_url(raw: &str, auth: &AuthEnv) -> RemoteTestResult {
    let url = raw.trim();
    if url.is_empty() {
        return RemoteTestResult {
            ok: false,
            message: "Enter a remote URL first".into(),
        };
    }
    let cwd = std::env::temp_dir();
    let args = ["ls-remote", url, "HEAD"];
    let env = env_refs(auth);
    let run = git_with_env(&cwd, &args, &env);
    match tokio::time::timeout(std::time::Duration::from_secs(20), run).await {
        Ok(Ok(_)) => {
            log::info!(target: "git", "remote url test ok ({})", mask_url(url));
            RemoteTestResult {
                ok: true,
                message: "Remote URL is reachable".into(),
            }
        }
        Ok(Err(e)) => {
            let message = format!("Command failed: git ls-remote {url} HEAD\n{e}");
            // The message embeds the URL as typed, so it is masked as well (Electron only masks the `(url)` part).
            log::warn!(target: "git", "remote url test failed ({}): {}", mask_url(url), mask_url(&message.chars().take(200).collect::<String>()));
            RemoteTestResult {
                ok: false,
                message: message.chars().take(300).collect(),
            }
        }
        Err(_) => RemoteTestResult {
            ok: false,
            message: "Command timed out: git ls-remote".into(),
        },
    }
}

pub async fn clone(url: &str, dest: &Path, auth: &AuthEnv) -> Result<(), String> {
    let parent = dest.parent().ok_or("Invalid destination")?;
    git_with_env(
        parent,
        &["clone", url, &dest.to_string_lossy()],
        &env_refs(auth),
    )
    .await
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pull_change_count() {
        assert_eq!(
            pull_changes(
                "Updating a..b\nFast-forward\n a.txt | 2 +-\n 3 files changed, 4 insertions(+), 1 deletion(-)\n"
            ),
            3
        );
        assert_eq!(pull_changes("Already up to date.\n"), 0);
    }

    #[test]
    fn remotes_from_remote_v() {
        let text = "origin\tgit@github.com:a/b.git (fetch)\norigin\tgit@github.com:a/b.git (push)\nup\thttps://x/y (push)\n";
        assert_eq!(
            parse_remotes(text),
            vec![
                RemoteInfo {
                    name: "origin".into(),
                    url: "git@github.com:a/b.git".into()
                },
                RemoteInfo {
                    name: "up".into(),
                    url: "https://x/y".into()
                },
            ]
        );
    }

    #[test]
    fn ssh_hosts() {
        assert_eq!(
            ssh_host_from_url("git@gitlab.com:group/repo.git").as_deref(),
            Some("gitlab.com")
        );
        assert_eq!(
            ssh_host_from_url("ssh://git@host.example:2222/r.git").as_deref(),
            Some("host.example")
        );
        assert_eq!(ssh_host_from_url("https://github.com/a/b.git"), None);
        assert_eq!(ssh_host_from_url(""), None);
    }

    #[test]
    fn lease_error_explains_stale_info() {
        assert!(
            lease_error("! [rejected] main (stale info)".into(), "main")
                .starts_with("error: Could not force push \"main\"")
        );
        assert_eq!(lease_error("other".into(), "main"), "other");
    }
}
