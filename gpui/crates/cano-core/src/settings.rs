//! `<appData>/settings.json` and `recent.json` — the mirror of `readAppSettings` / `writeAppSettings` / `recent:*` in
//! `src/main/ipc/app.ts`. Every read tolerates a missing or broken file; writes never fail the caller's operation.
//!
//! The data directory is this crate's only host input: callers resolve it once (`data_dir()`) and pass the `&Path`
//! around. Tauri's `app_data_dir()` and this default resolve to the same folder (the app identifier
//! `com.jutipong.git-cano`), so both shells read and write the same files.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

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

/// App identifier folder, matching Tauri's `app_data_dir()` for `com.jutipong.git-cano`.
const APP_DIR_NAME: &str = "com.jutipong.git-cano";

/// App data dir (settings, recent, auth, AI config). `GIT_CANO_DATA_DIR` overrides it so tests never touch the user's real files —
/// the Electron e2e suite isolates `userData` the same way with `--user-data-dir`.
pub fn data_dir() -> PathBuf {
    let dir = std::env::var_os("GIT_CANO_DATA_DIR")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(default_data_dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn default_data_dir() -> PathBuf {
    let env = |k: &str| {
        std::env::var_os(k)
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
    };
    if cfg!(target_os = "macos") {
        env("HOME")
            .map(|h| {
                h.join("Library")
                    .join("Application Support")
                    .join(APP_DIR_NAME)
            })
            .unwrap_or_else(|| std::env::temp_dir().join("git-cano"))
    } else if cfg!(windows) {
        env("APPDATA")
            .map(|a| a.join(APP_DIR_NAME))
            .unwrap_or_else(|| std::env::temp_dir().join("git-cano"))
    } else {
        env("XDG_DATA_HOME")
            .or_else(|| env("HOME").map(|h| h.join(".local").join("share")))
            .map(|d| d.join(APP_DIR_NAME))
            .unwrap_or_else(|| std::env::temp_dir().join("git-cano"))
    }
}

fn settings_file(dir: &Path) -> PathBuf {
    dir.join("settings.json")
}

fn recent_file(dir: &Path) -> PathBuf {
    dir.join("recent.json")
}

pub fn read(dir: &Path) -> AppSettings {
    std::fs::read_to_string(settings_file(dir))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Merges `patch` into the stored settings (only the fields it sets).
pub fn write(dir: &Path, patch: impl FnOnce(&mut AppSettings)) {
    let mut settings = read(dir);
    patch(&mut settings);
    if let Ok(text) = serde_json::to_string(&settings) {
        let _ = std::fs::write(settings_file(dir), text);
    }
}

pub fn recent_list(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(recent_file(dir))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn recent_add(dir: &Path, path: &str) -> Result<(), String> {
    let mut list: Vec<String> = recent_list(dir).into_iter().filter(|p| p != path).collect();
    list.insert(0, path.to_string());
    list.truncate(10);
    std::fs::write(
        recent_file(dir),
        serde_json::to_string(&list).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

fn existing_dir(path: Option<String>) -> Option<String> {
    path.map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty() && Path::new(p).is_dir())
}

/// Folder-picker start: last clone root, else the parent of the most recent repo (`startDir`).
pub fn start_dir(dir: &Path) -> Option<String> {
    existing_dir(read(dir).last_clone_root).or_else(|| {
        recent_list(dir)
            .first()
            .and_then(|p| Path::new(p).parent())
            .map(|p| p.to_string_lossy().into_owned())
    })
}

/// Open-repo dialog start: last open root, else `start_dir` (`openStartDir`).
pub fn open_start_dir(dir: &Path) -> Option<String> {
    existing_dir(read(dir).last_open_root).or_else(|| start_dir(dir))
}
