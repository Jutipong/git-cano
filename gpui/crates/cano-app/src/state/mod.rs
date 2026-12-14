//! App state (plan §5.3): one GPUI entity per former Pinia store. This phase ships the persisted
//! `UiSettings` and `Workspaces` entities; `RepoStore`, `Terminals`, `Feedback`, … land with their phases.

pub mod feedback;
pub mod persist;
pub mod repo;
pub mod shortcuts;
pub mod terminal;
pub mod ui;
pub mod updater;
pub mod workspace;

use std::path::Path;

pub use ui::UiSettings;

/// One-time import of the Electron build's localStorage `ui`/`workspace` values into `ui.json`/`workspace.json`
/// (copy only, and only files the GPUI app does not have yet — the same rule `cano-core`'s file import uses).
/// Returns the file names written.
pub fn import_local_storage(data_dir: &Path) -> Vec<&'static str> {
    let Some(from) = cano_core::migrate::source_dir() else {
        return Vec::new();
    };
    let Some(entries) = cano_core::migrate::local_storage_entries(&from, data_dir) else {
        return Vec::new();
    };
    let mut written = Vec::new();
    for (key, value) in entries {
        let file = match key.as_str() {
            "ui" => ui::UI_FILE,
            "workspace" => workspace::WORKSPACE_FILE,
            _ => continue,
        };
        if data_dir.join(file).exists() {
            continue;
        }
        // Only a JSON object is a plausible store value; anything else is left for the defaults to replace.
        let valid = serde_json::from_str::<serde_json::Value>(&value).is_ok_and(|v| v.is_object());
        if valid && std::fs::write(data_dir.join(file), value).is_ok() {
            written.push(file);
        }
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::workspace::Workspaces;
    use crate::theme::ThemeName;

    /// Builds a miniature Electron profile (Chromium localStorage LevelDB) with `ui` + `workspace` entries,
    /// then checks the one-time import lands them as `ui.json`/`workspace.json` with the same effective values.
    #[test]
    fn imports_electron_local_storage_once() {
        let root =
            std::env::temp_dir().join(format!("git-cano-import-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let electron = root.join("electron");
        let data = root.join("gpui");
        let leveldb = electron.join("Local Storage").join("leveldb");
        std::fs::create_dir_all(&leveldb).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        let utf16 = |text: &str| -> Vec<u8> {
            let mut bytes = vec![0u8];
            bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
            bytes
        };
        {
            let options = rusty_leveldb::Options {
                create_if_missing: true,
                ..Default::default()
            };
            let mut db = rusty_leveldb::DB::open(&leveldb, options).unwrap();
            db.put(
                b"_file://\x00\x01ui",
                b"\x01{\"theme\":\"light-retro\",\"sidebarWidth\":321}",
            )
            .unwrap();
            let mut key = b"_file://\x00".to_vec();
            key.extend(utf16("workspace"));
            db.put(&key, &utf16("{\"names\":[\"Main\",\"งาน\"],\"active\":\"งาน\",\"sessions\":{\"งาน\":{\"paths\":[\"/repo\"],\"active\":0}}}")).unwrap();
            db.flush().unwrap();
        }

        // SAFETY: only this test reads GIT_CANO_ELECTRON_DIR; other tests in this binary do not touch the env.
        unsafe { std::env::set_var("GIT_CANO_ELECTRON_DIR", &electron) };
        let written = import_local_storage(&data);
        unsafe { std::env::remove_var("GIT_CANO_ELECTRON_DIR") };

        let mut written_sorted = written.clone();
        written_sorted.sort();
        assert_eq!(written_sorted, vec!["ui.json", "workspace.json"]);
        let ui = UiSettings::load(data.clone());
        // Dark-only decision: the imported `light-retro` value normalizes to `dark`, other settings carry over.
        assert_eq!(ui.theme_name(), ThemeName::Dark);
        assert_eq!(ui.sidebar_width, 321.0);
        let ws = Workspaces::load(data.clone());
        assert_eq!(ws.active, "งาน");
        assert_eq!(ws.session("งาน").unwrap().paths, vec!["/repo".to_string()]);

        // Second run: files exist and mine (the GPUI marker) blocks a re-import.
        unsafe { std::env::set_var("GIT_CANO_ELECTRON_DIR", &electron) };
        let second = import_local_storage(&data);
        unsafe { std::env::remove_var("GIT_CANO_ELECTRON_DIR") };
        assert!(second.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}
