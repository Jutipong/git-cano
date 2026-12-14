//! In-app updates — the mirror of `src/main/updater.ts`. Download/install runs only in the installed Windows build (as with
//! electron-updater); macOS and dev builds fall back to opening the release page. Feed: `latest.json` on the latest GitHub release,
//! verified with the updater public key in `tauri.conf.json` (`plugins.updater.pubkey`). Until that key is set the auto path stays
//! off, so a build without signing configured can never offer an unverifiable update.

use std::sync::Mutex;
use std::time::Duration;

use serde_json::json;
use tauri::{AppHandle, Emitter};
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::{Update, UpdaterExt};

/// Transient-failure pauses: 3 extra attempts, ~7s worst case.
const RETRY_DELAYS: [u64; 3] = [1000, 2000, 4000];

#[derive(Default)]
pub struct PendingUpdate(Mutex<Option<(Update, Vec<u8>)>>);

fn pubkey_configured(app: &AppHandle) -> bool {
    app.config()
        .plugins
        .0
        .get("updater")
        .and_then(|u| u.get("pubkey"))
        .and_then(|k| k.as_str())
        .is_some_and(|k| !k.trim().is_empty())
}

/// Installed Windows build only (and signing configured). macOS stays manual; dev is never auto.
pub fn can_auto(app: &AppHandle) -> bool {
    cfg!(windows) && !cfg!(debug_assertions) && pubkey_configured(app)
}

fn is_transient(message: &str) -> bool {
    let lower = message.to_lowercase();
    lower
        .split(|c: char| !c.is_ascii_digit())
        .any(|n| n.len() == 3 && n.starts_with('5'))
        || ["timed out", "timeout", "connection reset", "connection refused", "dns", "gateway"]
            .iter()
            .any(|k| lower.contains(k))
}

/// Short user-facing text instead of a raw transport error.
fn friendly(message: &str) -> String {
    if let Some(code) = message
        .split(|c: char| !c.is_ascii_digit())
        .find(|n| n.len() == 3 && n.starts_with('5'))
    {
        return format!("GitHub is temporarily unavailable (HTTP {code}). Try again in a moment.");
    }
    let lower = message.to_lowercase();
    if ["timed out", "timeout", "connection reset", "connection refused", "dns"]
        .iter()
        .any(|k| lower.contains(k))
    {
        return "Could not reach GitHub. Check your connection and try again.".into();
    }
    message.trim_start_matches("Error: ").to_string()
}

async fn with_retry<T, F, Fut>(label: &str, mut run: F) -> Result<T, String>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T, String>>,
{
    let mut attempt = 0;
    loop {
        match run().await {
            Ok(v) => return Ok(v),
            Err(e) => match RETRY_DELAYS.get(attempt) {
                Some(delay) if is_transient(&e) => {
                    log::warn!(target: "updater", "{label} failed (attempt {}), retrying in {delay}ms: {}", attempt + 1, friendly(&e));
                    tokio::time::sleep(Duration::from_millis(*delay)).await;
                    attempt += 1;
                }
                _ => {
                    log::warn!(target: "updater", "{label} failed: {}", friendly(&e));
                    return Err(friendly(&e));
                }
            },
        }
    }
}

/// The feed of the release the renderer's check found: the configured `…/releases/latest/download/latest.json` with `latest` swapped
/// for `download/<tag>`. The release marked latest on GitHub stays on the Electron app's 1.x line, which has no Tauri feed.
fn feed_url(app: &AppHandle, tag: &str) -> Result<tauri::Url, String> {
    let tag = tag.trim();
    if tag.is_empty() || !tag.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')) {
        return Err("No update found".into());
    }
    let configured = app
        .config()
        .plugins
        .0
        .get("updater")
        .and_then(|u| u.get("endpoints"))
        .and_then(|e| e.get(0))
        .and_then(|e| e.as_str())
        .ok_or("No update feed configured")?;
    tauri::Url::parse(&feed_for_tag(configured, tag)?).map_err(|e| e.to_string())
}

fn feed_for_tag(configured: &str, tag: &str) -> Result<String, String> {
    const LATEST: &str = "/releases/latest/download/";
    if !configured.contains(LATEST) {
        return Err(format!("Update feed is not a releases/latest URL: {configured}"));
    }
    Ok(configured.replacen(LATEST, &format!("/releases/download/{tag}/"), 1))
}

/// Re-validates through the feed, then downloads (progress as `update:progress`). Resolves with the downloaded version.
pub async fn download(app: &AppHandle, pending: &PendingUpdate, tag: &str) -> Result<String, String> {
    if !can_auto(app) {
        return Err("Automatic download is only available in the installed Windows app".into());
    }
    let feed = feed_url(app, tag)?;
    let updater = app
        .updater_builder()
        .endpoints(vec![feed])
        .and_then(|builder| builder.build())
        .map_err(|e| e.to_string())?;
    let update = with_retry("checkForUpdates", || async { updater.check().await.map_err(|e| e.to_string()) })
        .await?
        .ok_or("No update found")?;
    let version = update.version.clone();
    log::info!(target: "updater", "downloading {version}");
    let started = std::time::Instant::now();
    let bytes = with_retry("downloadUpdate", || {
        let (update, emitter) = (update.clone(), app.clone());
        let mut transferred: u64 = 0;
        async move {
            update
                .download(
                    move |chunk, total| {
                        transferred += chunk as u64;
                        let secs = started.elapsed().as_secs_f64().max(0.001);
                        let total = total.unwrap_or(0);
                        let percent = if total > 0 {
                            (transferred as f64 / total as f64 * 100.0).round()
                        } else {
                            0.0
                        };
                        let progress = json!({
                            "percent": percent,
                            "bytesPerSecond": (transferred as f64 / secs).round(),
                            "transferred": transferred,
                            "total": total,
                        });
                        let _ = emitter.emit("update:progress", json!([progress]));
                    },
                    || {},
                )
                .await
                .map_err(|e| e.to_string())
        }
    })
    .await
    .inspect_err(|e| {
        let _ = app.emit("update:error", json!([e]));
    })?;
    log::info!(target: "updater", "downloaded {version}");
    let _ = app.emit("update:downloaded", json!([{ "version": version }]));
    *pending.0.lock().unwrap_or_else(|p| p.into_inner()) = Some((update, bytes));
    Ok(version)
}

/// Installs the downloaded update and restarts.
pub fn install(app: &AppHandle, pending: &PendingUpdate) -> Result<(), String> {
    if !can_auto(app) {
        return Err("Automatic install is only available in the installed Windows app".into());
    }
    let (update, bytes) = pending
        .0
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take()
        .ok_or("No downloaded update to install")?;
    update.install(bytes).map_err(|e| e.to_string())?;
    app.restart();
}

/// Manual fallback (macOS / dev): opens the release page.
pub fn open_release(app: &AppHandle, url: &str) -> Result<(), String> {
    let target = url.trim();
    if !target.to_ascii_lowercase().starts_with("https://") {
        return Err("Invalid release URL".into());
    }
    app.opener().open_url(target, None::<&str>).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transient_and_friendly_messages() {
        assert!(is_transient("server returned 503 Service Unavailable"));
        assert!(is_transient("operation timed out"));
        assert!(!is_transient("signature verification failed"));
        assert_eq!(
            friendly("HTTP 502 Bad Gateway"),
            "GitHub is temporarily unavailable (HTTP 502). Try again in a moment."
        );
        assert_eq!(
            friendly("connection refused"),
            "Could not reach GitHub. Check your connection and try again."
        );
        assert_eq!(friendly("Error: No update found"), "No update found");
    }

    #[test]
    fn feed_points_at_the_found_release_not_latest() {
        assert_eq!(
            feed_for_tag(
                "https://github.com/Jutipong/git-cano/releases/latest/download/latest.json",
                "v2.0.0-preview.2"
            )
            .unwrap(),
            "https://github.com/Jutipong/git-cano/releases/download/v2.0.0-preview.2/latest.json"
        );
        assert!(feed_for_tag("https://example.com/latest.json", "v2.0.0").is_err());
    }
}
