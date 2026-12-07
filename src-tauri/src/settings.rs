//! `<appData>/settings.json` and `recent.json` — the mirror of `readAppSettings` / `writeAppSettings` / `recent:*` in
//! `src/main/ipc/app.ts`. Every read tolerates a missing or broken file; writes never fail the caller's operation.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_accelerators: Option<bool>,
    /// Missing means on (the default); only an explicit `false` turns the worktree watcher off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worktree_watcher: Option<bool>,
    /// WebView2 GPU (Windows). Missing means off: the GPU process alone holds ~45 MB, and the UI still scrolls at full frame
    /// rate without it. Read once when the window is built, so a change applies on the next launch.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hardware_acceleration: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_clone_root: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_open_root: Option<String>,
}

/// App data dir (settings, recent, auth, AI config). `GIT_CANO_DATA_DIR` overrides it so tests never touch the user's real files —
/// the Electron e2e suite isolates `userData` the same way with `--user-data-dir`.
pub fn data_dir(app: &AppHandle) -> PathBuf {
    let dir = std::env::var_os("GIT_CANO_DATA_DIR")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| app.path().app_data_dir().unwrap_or_else(|_| std::env::temp_dir().join("git-cano")));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn settings_file(app: &AppHandle) -> PathBuf {
    data_dir(app).join("settings.json")
}

fn recent_file(app: &AppHandle) -> PathBuf {
    data_dir(app).join("recent.json")
}

pub fn read(app: &AppHandle) -> AppSettings {
    std::fs::read_to_string(settings_file(app))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Merges `patch` into the stored settings (only the fields it sets).
pub fn write(app: &AppHandle, patch: impl FnOnce(&mut AppSettings)) {
    let mut settings = read(app);
    patch(&mut settings);
    if let Ok(text) = serde_json::to_string(&settings) {
        let _ = std::fs::write(settings_file(app), text);
    }
}

pub fn recent_list(app: &AppHandle) -> Vec<String> {
    std::fs::read_to_string(recent_file(app))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn recent_add(app: &AppHandle, path: &str) -> Result<(), String> {
    let mut list: Vec<String> = recent_list(app).into_iter().filter(|p| p != path).collect();
    list.insert(0, path.to_string());
    list.truncate(10);
    std::fs::write(recent_file(app), serde_json::to_string(&list).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn existing_dir(path: Option<String>) -> Option<String> {
    path.map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty() && Path::new(p).is_dir())
}

/// Folder-picker start: last clone root, else the parent of the most recent repo (`startDir`).
pub fn start_dir(app: &AppHandle) -> Option<String> {
    existing_dir(read(app).last_clone_root).or_else(|| {
        recent_list(app)
            .first()
            .and_then(|p| Path::new(p).parent())
            .map(|p| p.to_string_lossy().into_owned())
    })
}

/// Open-repo dialog start: last open root, else `start_dir` (`openStartDir`).
pub fn open_start_dir(app: &AppHandle) -> Option<String> {
    existing_dir(read(app).last_open_root).or_else(|| start_dir(app))
}
