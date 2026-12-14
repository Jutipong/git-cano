//! In-app updates (Phase 8): the GPUI mirror of the renderer's `stores/updater.ts`
//! check plus `src-tauri/src/updater.rs` download/install, minus Tauri's feed —
//! the check reads the release list (never `/releases/latest`: the Electron 1.x
//! line owns that mark), and the download fetches the release's NSIS setup
//! asset plus its detached minisign signature, verified against the signing
//! public key baked in at build time (`CANO_UPDATER_PUBKEY`).
//!
//! Auto download/install runs only in the installed Windows build with a
//! signing key configured; everywhere else the update button opens the GitHub
//! release page, like the Electron/Tauri shells' macOS path.

use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use gpui::{Context, Entity};

use crate::runtime;
use crate::state::feedback::{Feedback, ToastKind};

pub const REPO: &str = "Jutipong/git-cano";

#[derive(Debug, Clone)]
pub struct GhRelease {
    pub tag: String,
    pub name: String,
    pub body: String,
    pub html_url: String,
    pub published_at: String,
    pub draft: bool,
    pub prerelease: bool,
}

fn major_of(version: &str) -> i64 {
    let v = version.trim().trim_start_matches(['v', 'V']);
    let head = v.split(|c: char| !c.is_ascii_digit()).next().unwrap_or("");
    head.parse().unwrap_or(0)
}

/// Port of `compareVersions` (`stores/updater.ts`).
pub fn compare_versions(a: &str, b: &str) -> i32 {
    fn norm(v: &str) -> Vec<i64> {
        v.trim()
            .trim_start_matches(['v', 'V'])
            .split('-')
            .next()
            .unwrap_or("")
            .split('.')
            .map(|n| n.parse::<i64>().unwrap_or(0))
            .collect()
    }
    let pa = norm(a);
    let pb = norm(b);
    for i in 0..pa.len().max(pb.len()) {
        let diff = pa.get(i).copied().unwrap_or(0) - pb.get(i).copied().unwrap_or(0);
        if diff != 0 {
            return diff.signum() as i32;
        }
    }
    let pre_a: i32 = if a.contains('-') { 0 } else { 1 };
    let pre_b: i32 = if b.contains('-') { 0 } else { 1 };
    if pre_a != pre_b {
        return (pre_a - pre_b).signum() as i32;
    }
    if pre_a == 0 {
        return compare_prerelease(a, b);
    }
    0
}

fn compare_prerelease(a: &str, b: &str) -> i32 {
    let pa: Vec<&str> = a.split('-').nth(1).unwrap_or("").split('.').collect();
    let pb: Vec<&str> = b.split('-').nth(1).unwrap_or("").split('.').collect();
    for i in 0..pa.len().max(pb.len()) {
        let (Some(x), Some(y)) = (pa.get(i), pb.get(i)) else {
            return if pa.get(i).is_none() { -1 } else { 1 };
        };
        let num_a: Option<i64> = if x.chars().all(|c| c.is_ascii_digit()) && !x.is_empty() {
            x.parse().ok()
        } else {
            None
        };
        let num_b: Option<i64> = if y.chars().all(|c| c.is_ascii_digit()) && !y.is_empty() {
            y.parse().ok()
        } else {
            None
        };
        if let (Some(na), Some(nb)) = (num_a, num_b) {
            if na != nb {
                return (na - nb).signum() as i32;
            }
            continue;
        }
        if (num_a.is_none()) != (num_b.is_none()) {
            return if num_a.is_none() { 1 } else { -1 };
        }
        if x != y {
            return if x > y { 1 } else { -1 };
        }
    }
    0
}

/// Port of `releasesForApp`: own major line only, no drafts, pre-releases
/// only for a pre-release build; newest first.
pub fn releases_for_app(list: Vec<GhRelease>, current: &str) -> Vec<GhRelease> {
    let major = major_of(current);
    let wants_prereleases = current.contains('-');
    let mut out: Vec<GhRelease> = list
        .into_iter()
        .filter(|r| !r.draft && !r.tag.is_empty() && major_of(&r.tag) == major)
        .filter(|r| wants_prereleases || !r.prerelease)
        .collect();
    out.sort_by(|x, y| compare_versions(&y.tag, &x.tag).cmp(&0));
    out
}

fn parse_releases(value: &serde_json::Value) -> Vec<GhRelease> {
    let list = value.as_array().cloned().unwrap_or_default();
    list.iter()
        .map(|r| GhRelease {
            tag: r.get("tag_name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            name: r.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            body: r.get("body").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            html_url: r.get("html_url").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            published_at: r.get("published_at").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            draft: r.get("draft").and_then(|v| v.as_bool()).unwrap_or(false),
            prerelease: r.get("prerelease").and_then(|v| v.as_bool()).unwrap_or(false),
        })
        .collect()
}

/// The GitHub release list (50 newest), unfiltered — callers run it through
/// `releases_for_app`. Runs blocking HTTP on the core runtime's pool.
pub async fn fetch_releases() -> Result<Vec<GhRelease>, String> {
    tokio::task::spawn_blocking(|| -> Result<Vec<GhRelease>, String> {
        let mut res = ureq::get(format!("https://api.github.com/repos/{REPO}/releases?per_page=50"))
            .header("user-agent", "git-cano")
            .header("accept", "application/vnd.github+json")
            .call()
            .map_err(|e| e.to_string())?;
        let body: String = res.body_mut().read_to_string().map_err(|e| e.to_string())?;
        let value: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
        Ok(parse_releases(&value))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// `(name, browser_download_url)` for every asset of one release tag.
pub async fn fetch_release_assets(tag: &str) -> Result<Vec<(String, String)>, String> {
    let tag = tag.to_string();
    tokio::task::spawn_blocking(move || -> Result<Vec<(String, String)>, String> {
        let mut res = ureq::get(format!("https://api.github.com/repos/{REPO}/releases/tags/{tag}"))
            .header("user-agent", "git-cano")
            .header("accept", "application/vnd.github+json")
            .call()
            .map_err(|e| e.to_string())?;
        let body: String = res.body_mut().read_to_string().map_err(|e| e.to_string())?;
        let value: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
        let assets = value
            .get("assets")
            .and_then(|a| a.as_array())
            .cloned()
            .unwrap_or_default();
        Ok(assets
            .iter()
            .map(|a| {
                (
                    a.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    a.get("browser_download_url")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                )
            })
            .collect())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Downloads `url` to `dest` in chunks, reporting bytes read (and the total
/// when the server sends Content-Length) through `progress` — `(done, total)`,
/// total 0 = unknown. Blocking; call on a blocking thread.
fn download_blocking(
    url: &str,
    dest: &std::path::Path,
    progress: &Arc<(AtomicU64, AtomicU64)>,
) -> Result<(), String> {
    let mut res = ureq::get(url)
        .header("user-agent", "git-cano")
        .call()
        .map_err(|e| e.to_string())?;
    let total = res.body().content_length().unwrap_or(0);
    progress.1.store(total, Ordering::Relaxed);
    let mut file = std::fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut reader = res.body_mut().as_reader();
    let mut buf = [0u8; 64 * 1024];
    let mut done: u64 = 0;
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        std::io::Write::write_all(&mut file, &buf[..n]).map_err(|e| e.to_string())?;
        done += n as u64;
        progress.0.store(done, Ordering::Relaxed);
    }
    Ok(())
}

fn updater_pubkey() -> Option<&'static str> {
    option_env!("CANO_UPDATER_PUBKEY").filter(|k| !k.trim().is_empty())
}

/// Installed Windows build only, and only with a signing key baked in — a
/// build without one can never offer an unverifiable update (same rule as the
/// Tauri shell's `can_auto`).
pub fn can_auto() -> bool {
    cfg!(windows) && !cfg!(debug_assertions) && updater_pubkey().is_some()
}

fn verify_signature(data: &[u8], signature_text: &str) -> bool {
    updater_pubkey().is_some_and(|key| verify_with_key(key, data, signature_text))
}

fn verify_with_key(key: &str, data: &[u8], signature_text: &str) -> bool {
    let Ok(public_key) = minisign_verify::PublicKey::from_base64(key) else {
        return false;
    };
    let Ok(signature) = minisign_verify::Signature::decode(signature_text) else {
        return false;
    };
    public_key.verify(data, &signature, false).is_ok()
}

/// Short user-facing text instead of a raw transport error (mirror of the
/// Tauri updater's `friendly`).
fn friendly(message: &str) -> String {
    let lower = message.to_lowercase();
    if let Some(code) = lower
        .split(|c: char| !c.is_ascii_digit())
        .find(|n| n.len() == 3 && n.starts_with('5'))
    {
        return format!("GitHub is temporarily unavailable (HTTP {code}). Try again in a moment.");
    }
    if lower.contains("timed out")
        || lower.contains("timeout")
        || lower.contains("connection reset")
        || lower.contains("connection refused")
        || lower.contains("dns")
    {
        return "Could not reach GitHub. Check your connection and try again.".into();
    }
    message.trim_start_matches("Error: ").to_string()
}

#[derive(Debug, Clone)]
pub enum UpdateStatus {
    Idle,
    Checking,
    Available { tag: String, version: String, html_url: String },
    Downloading { tag: String, pct: u8 },
    Downloaded { tag: String, path: PathBuf },
    UpToDate,
    Error(String),
}

pub struct UpdaterDeps {
    pub feedback: Entity<Feedback>,
}

pub struct UpdaterStore {
    feedback: Entity<Feedback>,
    pub status: UpdateStatus,
    check_seq: u64,
}

fn version_of(tag: &str) -> String {
    tag.trim_start_matches(['v', 'V']).to_string()
}

/// The Settings → Updates status line (GeneralSettings.vue `updateStatus`); `None` keeps the default hint.
pub fn status_text(status: &UpdateStatus) -> Option<String> {
    let current = env!("CARGO_PKG_VERSION");
    match status {
        UpdateStatus::Idle => None,
        UpdateStatus::Checking => Some("Checking…".into()),
        UpdateStatus::Available { version, .. } => Some(format!("Update available: v{current} → {version}")),
        UpdateStatus::Downloading { pct, .. } => Some(format!("Downloading… {pct}%")),
        UpdateStatus::Downloaded { tag, .. } => {
            Some(format!("Ready to install {} — restart to apply", version_of(tag)))
        }
        UpdateStatus::UpToDate => Some(format!("You're up to date (v{current})")),
        UpdateStatus::Error(message) => Some(format!("Check failed: {message}")),
    }
}

impl UpdaterStore {
    pub fn new(cx: &mut Context<Self>, deps: UpdaterDeps) -> UpdaterStore {
        let _ = cx;
        UpdaterStore {
            feedback: deps.feedback,
            status: UpdateStatus::Idle,
            check_seq: 0,
        }
    }

    /// Fetch the release list and compare (the renderer's `checkForUpdate`).
    /// A manual check reports through a toast; a silent one only surfaces an
    /// available update in the sidebar button.
    pub fn check(&mut self, manual: bool, cx: &mut Context<Self>) {
        if matches!(self.status, UpdateStatus::Downloading { .. } | UpdateStatus::Downloaded { .. }) {
            return;
        }
        self.status = UpdateStatus::Checking;
        self.check_seq += 1;
        let seq = self.check_seq;
        let current = env!("CARGO_PKG_VERSION").to_string();
        let rx = runtime::core_task(async move {
            let list = fetch_releases().await?;
            Ok::<_, String>(releases_for_app(list, &current))
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                if view.check_seq != seq {
                    return;
                }
                match result {
                    Ok(Ok(list)) => {
                        let current = env!("CARGO_PKG_VERSION");
                        match list.first() {
                            Some(newest) if compare_versions(&newest.tag, current) > 0 => {
                                let version = version_of(&newest.tag);
                                view.status = UpdateStatus::Available {
                                    tag: newest.tag.clone(),
                                    version: version.clone(),
                                    html_url: newest.html_url.clone(),
                                };
                                if manual {
                                    view.feedback.update(cx, |fb, cx| {
                                        fb.notify(format!("Version {version} is available"), Some(ToastKind::Info));
                                        cx.notify();
                                    });
                                }
                            }
                            _ => {
                                view.status = UpdateStatus::UpToDate;
                                if manual {
                                    view.feedback.update(cx, |fb, cx| {
                                        fb.notify("You're up to date", Some(ToastKind::Success));
                                        cx.notify();
                                    });
                                }
                            }
                        }
                    }
                    Ok(Err(e)) => {
                        log::warn!(target: "updater", "check failed: {e}");
                        view.status = UpdateStatus::Idle;
                        if manual {
                            view.feedback.update(cx, |fb, cx| {
                                fb.notify_error(friendly(&e));
                                cx.notify();
                            });
                        }
                    }
                    Err(_) => {
                        view.status = UpdateStatus::Idle;
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Download (and verify) the setup asset for `tag`. Without auto-update
    /// capability this opens the release page instead — the caller's `manual`
    /// entry points (sidebar button, changelog footer) both land here.
    pub fn download(&mut self, tag: String, html_url: String, cx: &mut Context<Self>) {
        log::info!(
            target: "updater",
            "download requested for {tag} (can_auto={} pubkey={})",
            can_auto(),
            updater_pubkey().is_some()
        );
        if !can_auto() {
            open_in_browser(&html_url);
            return;
        }
        if matches!(self.status, UpdateStatus::Downloading { .. } | UpdateStatus::Downloaded { .. }) {
            return;
        }
        let version = version_of(&tag);
        let setup_name = format!("git-cano-{version}-setup.exe");
        let progress = Arc::new((AtomicU64::new(0), AtomicU64::new(0)));
        let progress_poll = progress.clone();
        self.status = UpdateStatus::Downloading { tag: tag.clone(), pct: 0 };
        cx.notify();

        // Progress watcher: repaint the sidebar/changelog buttons as bytes land.
        let tag_watch = tag.clone();
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(250)).await;
            let done = progress_poll.0.load(Ordering::Relaxed);
            let total = progress_poll.1.load(Ordering::Relaxed);
            let pct = if total > 0 {
                ((done.saturating_mul(100)) / total).min(100) as u8
            } else {
                0
            };
            let cont = this
                .update(cx, |view, cx| {
                    match &view.status {
                        UpdateStatus::Downloading { tag, pct: current } if *tag == tag_watch => {
                            if *current != pct {
                                view.status = UpdateStatus::Downloading {
                                    tag: tag_watch.clone(),
                                    pct,
                                };
                                cx.notify();
                            }
                            true
                        }
                        _ => false,
                    }
                })
                .is_ok();
            if !cont {
                break;
            }
        })
        .detach();

        let dest_dir = std::env::temp_dir().join("git-cano-update");
        let dest = dest_dir.join(&setup_name);
        let tag_done = tag.clone();
        let dest_done = dest.clone();
        let rx = runtime::core_task(async move {
            let assets = fetch_release_assets(&tag).await?;
            let find = |suffix: &str| -> Result<String, String> {
                assets
                    .iter()
                    .find(|(name, _)| name == suffix)
                    .map(|(_, url)| url.clone())
                    .ok_or_else(|| format!("The {version} release has no {suffix} asset"))
            };
            let setup_url = find(&setup_name)?;
            let sig_url = find(&format!("{setup_name}.sig"))?;
            tokio::task::spawn_blocking(move || -> Result<(), String> {
                std::fs::create_dir_all(&dest_dir).map_err(|e| e.to_string())?;
                download_blocking(&setup_url, &dest, &progress)?;
                // Fetch the detached signature, then verify before anything runs it.
                let mut res = ureq::get(&sig_url)
                    .header("user-agent", "git-cano")
                    .call()
                    .map_err(|e| e.to_string())?;
                let sig_text: String =
                    res.body_mut().read_to_string().map_err(|e| e.to_string())?;
                let data = std::fs::read(&dest).map_err(|e| e.to_string())?;
                if !verify_signature(&data, &sig_text) {
                    let _ = std::fs::remove_file(&dest);
                    return Err("SIGNATURE".to_string());
                }
                Ok(())
            })
            .await
            .map_err(|e| e.to_string())?
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                match result {
                    Ok(Ok(())) => {
                        log::info!(target: "updater", "download verified for {tag_done}");
                        view.status = UpdateStatus::Downloaded { tag: tag_done.clone(), path: dest_done.clone() };
                        view.feedback.update(cx, |fb, cx| {
                            fb.notify(
                                format!("Version {} downloaded — restart to install", version_of(&tag_done)),
                                Some(ToastKind::Success),
                            );
                            cx.notify();
                        });
                    }
                    Ok(Err(e)) => {
                        let message = if e == "SIGNATURE" {
                            "The update's signature didn't verify, so it was discarded.".to_string()
                        } else {
                            friendly(&e)
                        };
                        log::warn!(target: "updater", "download failed: {message}");
                        view.status = UpdateStatus::Error(message.clone());
                        view.feedback.update(cx, |fb, cx| {
                            fb.notify_error(message);
                            cx.notify();
                        });
                    }
                    Err(_) => {
                        view.status = UpdateStatus::Idle;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Run the verified installer silently, then quit so it can replace the
    /// running executable (per-user NSIS install, no elevation).
    pub fn install(&mut self, cx: &mut Context<Self>) {
        let UpdateStatus::Downloaded { path, .. } = &self.status else {
            log::info!(target: "updater", "install requested but status is {:?}", self.status);
            return;
        };
        log::info!(target: "updater", "installing update from {}", path.display());
        let path = path.clone();
        match std::process::Command::new(&path).arg("/S").spawn() {
            Ok(_) => {
                self.feedback.update(cx, |fb, cx| {
                    fb.notify("Installing the update — restarting…", Some(ToastKind::Info));
                    cx.notify();
                });
                cx.spawn(async move |_this, cx| {
                    cx.background_executor().timer(Duration::from_millis(800)).await;
                    cx.update(|app| app.quit());
                })
                .detach();
            }
            Err(e) => {
                self.feedback.update(cx, |fb, cx| {
                    fb.notify_error(format!("Couldn't start the installer: {e}"));
                    cx.notify();
                });
            }
        }
        cx.notify();
    }
}

fn open_in_browser(url: &str) {
    if url.is_empty() {
        return;
    }
    #[cfg(windows)]
    {
        // explorer.exe takes the URL as one argument; `cmd /c start` would run anything after a `&` in it.
        let _ = std::process::Command::new("explorer.exe")
            .arg(url)
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_check_accepts_only_the_signed_bytes() {
        let keys = minisign::KeyPair::generate_unencrypted_keypair(minisign::KeyAlgorithm::Ed25519).unwrap();
        let setup = b"setup.exe bytes";
        let signature = minisign::sign(Some(&keys.pk), &keys.sk, &setup[..], None, None).unwrap().into_string();
        let key = keys.pk.to_base64();
        assert!(verify_with_key(&key, setup, &signature));
        assert!(!verify_with_key(&key, b"tampered bytes", &signature));
        assert!(!verify_with_key(&key, setup, "not a signature"));
        let other = minisign::KeyPair::generate_unencrypted_keypair(minisign::KeyAlgorithm::Ed25519).unwrap();
        assert!(!verify_with_key(&other.pk.to_base64(), setup, &signature));
    }

    #[test]
    fn compare_versions_orders_the_release_lines() {
        assert!(compare_versions("v3.0.1", "3.0.0") > 0);
        assert!(compare_versions("3.0.0", "v3.0.1") < 0);
        assert_eq!(compare_versions("v3.0.0", "3.0.0"), 0);
        // Other major lines never win a comparison against this app's version.
        assert!(compare_versions("v2.9.9", "3.0.0") < 0);
        assert!(compare_versions("3.0.0", "v1.9.15") > 0);
        assert!(compare_versions("v3.1.0-beta.1", "3.1.0") < 0);
        assert!(compare_versions("3.1.0-beta.2", "v3.1.0-beta.1") > 0);
    }

    #[test]
    fn releases_for_app_keeps_only_the_own_major_line() {
        let mk = |tag: &str, draft: bool, prerelease: bool| GhRelease {
            tag: tag.to_string(),
            name: String::new(),
            body: String::new(),
            html_url: String::new(),
            published_at: String::new(),
            draft,
            prerelease,
        };
        let list = vec![
            mk("v3.0.0", false, false),
            mk("v2.9.0", false, false),
            mk("v3.1.0", true, false),
            mk("v3.2.0-beta.1", false, true),
            mk("v3.0.1", false, false),
        ];
        let kept: Vec<String> = releases_for_app(list.clone(), "3.0.0")
            .iter()
            .map(|r| r.tag.clone())
            .collect();
        assert_eq!(kept, vec!["v3.0.1", "v3.0.0"]);
        // A pre-release build sees its own line's pre-releases too.
        let kept: Vec<String> = releases_for_app(list, "3.2.0-beta.1")
            .iter()
            .map(|r| r.tag.clone())
            .collect();
        assert_eq!(kept, vec!["v3.2.0-beta.1", "v3.0.1", "v3.0.0"]);
    }
}
