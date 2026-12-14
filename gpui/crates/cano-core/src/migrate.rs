//! First-run import from the Electron build: copies the user's config files out of Electron's `userData` into the Tauri data dir so
//! switching shells keeps settings, credentials, the AI config and recent repos. Copy only — the Electron files are never modified —
//! and only files the Tauri side does not have yet; a marker file makes it run once.
//!
//! Renderer localStorage (workspace tabs, UI preferences) lives in Chromium's LevelDB inside Electron's `userData`; it is read from a
//! copy of that database and handed to the main window as a one-time init script (see [`local_storage_script`]).

use std::path::{Path, PathBuf};

const FILES: &[&str] = &[
    "settings.json",
    "auth.json",
    "opencode.json",
    "recent.json",
    "github-profile.json",
    "github-avatar.bin",
];
/// Files holding secrets keep owner-only permissions (Unix mode bits; Windows ACLs follow the user profile).
#[cfg_attr(not(unix), allow(dead_code))]
const PRIVATE: &[&str] = &["auth.json", "opencode.json"];
const MARKER: &str = ".imported-from-electron";

/// Where to import from: Electron's `userData`, or `GIT_CANO_ELECTRON_DIR` (a test profile). `None` when the data dir is overridden
/// without one: tests must never read the user's real Electron files.
pub fn source_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("GIT_CANO_ELECTRON_DIR").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    if std::env::var_os("GIT_CANO_DATA_DIR").is_some() {
        return None;
    }
    electron_user_data()
}

/// Electron's `userData` for this app (`app.getPath('userData')` with the package name `git-cano`).
fn electron_user_data() -> Option<PathBuf> {
    let env = |k: &str| {
        std::env::var_os(k)
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
    };
    let base = if cfg!(target_os = "macos") {
        env("HOME")?.join("Library").join("Application Support")
    } else if cfg!(windows) {
        env("APPDATA")?
    } else {
        env("XDG_CONFIG_HOME").or_else(|| env("HOME").map(|h| h.join(".config")))?
    };
    Some(base.join("git-cano"))
}

/// Copies the known files from `from` into `to` once. Returns the names that were imported.
pub fn import(from: &Path, to: &Path) -> Vec<&'static str> {
    if to.join(MARKER).exists() || !from.is_dir() || from == to {
        return Vec::new();
    }
    if std::fs::create_dir_all(to).is_err() {
        return Vec::new();
    }
    let mut imported = Vec::new();
    for name in FILES {
        let (src, dst) = (from.join(name), to.join(name));
        if !src.is_file() || dst.exists() || std::fs::copy(&src, &dst).is_err() {
            continue;
        }
        #[cfg(unix)]
        if PRIVATE.contains(name) {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dst, std::fs::Permissions::from_mode(0o600));
        }
        imported.push(*name);
    }
    let _ = std::fs::write(to.join(MARKER), imported.join("\n"));
    imported
}

/// The one-time localStorage import script for the main window (managed state; `None` when there is nothing to import).
pub struct LocalStorageSeed(pub Option<String>);

const LOCAL_STORAGE_MARKER: &str = ".imported-local-storage-from-electron";
/// Chromium's localStorage key prefix for the packaged Electron app's origin (`loadFile` → `file://`): `_<origin>\0<encoded key>`.
const FILE_ORIGIN_PREFIX: &[u8] = b"_file://\x00";

/// Once per Tauri data dir: a script that fills an empty localStorage with Electron's entries before the renderer reads it. `None`
/// when already done, when Electron left no localStorage, or when reading failed (retried on the next launch).
pub fn local_storage_script(from: &Path, to: &Path) -> Option<String> {
    let source = from.join("Local Storage").join("leveldb");
    if to.join(LOCAL_STORAGE_MARKER).exists() || !source.is_dir() {
        return None;
    }
    let entries = match read_electron_local_storage(&source) {
        Ok(entries) => entries,
        Err(e) => {
            log::warn!(target: "app", "could not read the Electron localStorage: {e}");
            return None;
        }
    };
    let keys: Vec<&str> = entries.iter().map(|(key, _)| key.as_str()).collect();
    let _ = std::fs::write(to.join(LOCAL_STORAGE_MARKER), keys.join("\n"));
    if entries.is_empty() {
        return None;
    }
    log::info!(target: "app", "imported localStorage from the Electron build: {}", keys.join(", "));
    // Only into an empty localStorage: the script runs on every load of the window, and Tauri's own state must win once it exists.
    let json = serde_json::to_string(&entries).ok()?;
    Some(format!(
        "try {{ if (localStorage.length === 0) for (const [k, v] of {json}) localStorage.setItem(k, v) }} catch {{}}"
    ))
}

/// Marker for the GPUI shell's own one-time import (separate from [`LOCAL_STORAGE_MARKER`]: the GPUI app shares the
/// data dir with Tauri, and either shell may be the first to import Electron's localStorage).
const GPUI_LOCAL_STORAGE_MARKER: &str = ".imported-local-storage-from-electron-gpui";

/// Once per data dir: Electron's localStorage entries as `(key, value)` pairs, for hosts without a webview localStorage
/// (the GPUI app turns the `ui`/`workspace` values into its `ui.json`/`workspace.json` files). `None` when already done,
/// when Electron left no localStorage, or when reading failed (retried on the next launch). Copy-only, like the rest of
/// this module: the LevelDB is read from a copy, so a running Electron build is never disturbed.
pub fn local_storage_entries(from: &Path, to: &Path) -> Option<Vec<(String, String)>> {
    let source = from.join("Local Storage").join("leveldb");
    if to.join(GPUI_LOCAL_STORAGE_MARKER).exists() || !source.is_dir() {
        return None;
    }
    let entries = match read_electron_local_storage(&source) {
        Ok(entries) => entries,
        Err(e) => {
            log::warn!(target: "app", "could not read the Electron localStorage: {e}");
            return None;
        }
    };
    let keys: Vec<&str> = entries.iter().map(|(key, _)| key.as_str()).collect();
    let _ = std::fs::create_dir_all(to);
    let _ = std::fs::write(to.join(GPUI_LOCAL_STORAGE_MARKER), keys.join("\n"));
    if entries.is_empty() {
        return None;
    }
    log::info!(target: "app", "imported localStorage from the Electron build: {}", keys.join(", "));
    Some(entries)
}

/// Reads the `file://` origin's entries from a copy of Electron's localStorage LevelDB: Electron may be running and holding its lock,
/// and opening a LevelDB writes to it (log recovery), which must never happen to the user's Electron data.
fn read_electron_local_storage(source: &Path) -> Result<Vec<(String, String)>, String> {
    // Unique per call: the script and entries imports (and their tests) may read concurrently.
    static COPY_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = COPY_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let copy =
        std::env::temp_dir().join(format!("git-cano-electron-ls-{}-{seq}", std::process::id()));
    let _ = std::fs::remove_dir_all(&copy);
    let result = copy_db(source, &copy).and_then(|()| read_file_origin(&copy));
    let _ = std::fs::remove_dir_all(&copy);
    result
}

fn copy_db(source: &Path, copy: &Path) -> Result<(), String> {
    std::fs::create_dir_all(copy).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(source)
        .map_err(|e| e.to_string())?
        .flatten()
    {
        let name = entry.file_name();
        if name == "LOCK" || !entry.path().is_file() {
            continue;
        }
        std::fs::copy(entry.path(), copy.join(&name))
            .map_err(|e| format!("{}: {e}", name.to_string_lossy()))?;
    }
    Ok(())
}

fn read_file_origin(db_dir: &Path) -> Result<Vec<(String, String)>, String> {
    use rusty_leveldb::LdbIterator;
    let options = rusty_leveldb::Options {
        create_if_missing: false,
        ..Default::default()
    };
    let mut db = rusty_leveldb::DB::open(db_dir, options).map_err(|e| e.to_string())?;
    let mut iter = db.new_iter().map_err(|e| e.to_string())?;
    let mut entries = Vec::new();
    while let Some((key, value)) = iter.next() {
        let Some(encoded_key) = key.strip_prefix(FILE_ORIGIN_PREFIX) else {
            continue;
        };
        if let (Some(key), Some(value)) = (
            decode_chromium_string(encoded_key),
            decode_chromium_string(&value),
        ) {
            entries.push((key, value));
        }
    }
    Ok(entries)
}

/// Chromium stores each localStorage string with a format byte: 0 = UTF-16LE, 1 = Latin-1 (used when every char fits in one byte).
fn decode_chromium_string(bytes: &[u8]) -> Option<String> {
    let (format, data) = bytes.split_first()?;
    match format {
        0 => {
            let units: Vec<u16> = data
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .collect();
            Some(String::from_utf16_lossy(&units))
        }
        1 => Some(data.iter().map(|&byte| char::from(byte)).collect()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_missing_files_once_and_never_overwrites() {
        let root = std::env::temp_dir().join(format!("git-cano-migrate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (from, to) = (root.join("electron"), root.join("tauri"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(from.join("settings.json"), "{\"lastOpenRoot\":\"/x\"}").unwrap();
        std::fs::write(from.join("auth.json"), "{\"githubToken\":\"t\"}").unwrap();
        std::fs::write(from.join("recent.json"), "[\"/old\"]").unwrap();
        std::fs::write(from.join("Cookies"), "not ours").unwrap();
        std::fs::write(to.join("recent.json"), "[\"/new\"]").unwrap();

        let mut imported = import(&from, &to);
        imported.sort();
        assert_eq!(imported, vec!["auth.json", "settings.json"]);
        assert_eq!(
            std::fs::read_to_string(to.join("recent.json")).unwrap(),
            "[\"/new\"]",
            "existing Tauri files win"
        );
        assert!(
            !to.join("Cookies").exists(),
            "only the known config files are copied"
        );
        assert!(
            from.join("auth.json").exists(),
            "the Electron copy is left alone"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(to.join("auth.json"))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
        }

        // Runs once: a later Electron change is not pulled in again.
        std::fs::write(from.join("opencode.json"), "{}").unwrap();
        assert!(import(&from, &to).is_empty());
        assert!(!to.join("opencode.json").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Chromium's localStorage encoding: format byte 0 + UTF-16LE.
    fn utf16(text: &str) -> Vec<u8> {
        let mut bytes = vec![0];
        bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
        bytes
    }

    #[test]
    fn local_storage_is_read_from_a_copy_once() {
        let root = std::env::temp_dir().join(format!("git-cano-migrate-ls-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (from, to) = (root.join("electron"), root.join("tauri"));
        let source = from.join("Local Storage").join("leveldb");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        {
            let options = rusty_leveldb::Options {
                create_if_missing: true,
                ..Default::default()
            };
            let mut db = rusty_leveldb::DB::open(&source, options).unwrap();
            db.put(b"VERSION", b"1").unwrap();
            db.put(b"META:file://", b"meta").unwrap();
            db.put(b"_file://\x00\x01ui", b"\x01{\"theme\":\"dark\"}")
                .unwrap();
            db.put(
                b"_http://localhost:5173\x00\x01ui",
                b"\x01{\"theme\":\"dev\"}",
            )
            .unwrap();
            // Flush to an .ldb table (a long-used profile keeps most data there), then add a newer entry that stays in the log.
            db.flush().unwrap();
            db.compact_range(b"\x00", b"\xff").unwrap();
            let mut key = b"_file://\x00".to_vec();
            key.extend(utf16("workspace"));
            db.put(&key, &utf16("{\"names\":[\"งาน\"]}")).unwrap();
            db.flush().unwrap();
        }
        let source_files = || {
            let mut names: Vec<_> = std::fs::read_dir(&source)
                .unwrap()
                .flatten()
                .map(|e| (e.file_name(), e.metadata().unwrap().len()))
                .collect();
            names.sort();
            names
        };
        let before = source_files();

        let script = local_storage_script(&from, &to).expect("entries to import");
        assert!(
            script.contains("localStorage.length === 0"),
            "only fills an empty localStorage: {script}"
        );
        assert!(
            script.contains(r#"["ui","{\"theme\":\"dark\"}"]"#),
            "{script}"
        );
        assert!(
            script.contains(r#"["workspace","{\"names\":[\"งาน\"]}"]"#),
            "{script}"
        );
        assert!(
            !script.contains("dev"),
            "other origins are skipped: {script}"
        );
        assert_eq!(
            source_files(),
            before,
            "the Electron database is left untouched"
        );
        assert!(local_storage_script(&from, &to).is_none(), "runs once");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn local_storage_entries_are_returned_once_under_their_own_marker() {
        let root =
            std::env::temp_dir().join(format!("git-cano-migrate-entries-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (from, to) = (root.join("electron"), root.join("gpui"));
        let source = from.join("Local Storage").join("leveldb");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        {
            let options = rusty_leveldb::Options {
                create_if_missing: true,
                ..Default::default()
            };
            let mut db = rusty_leveldb::DB::open(&source, options).unwrap();
            db.put(b"_file://\x00\x01ui", b"\x01{\"theme\":\"light\"}")
                .unwrap();
            db.flush().unwrap();
        }

        let entries = local_storage_entries(&from, &to).expect("entries to import");
        assert_eq!(
            entries,
            vec![("ui".to_string(), "{\"theme\":\"light\"}".to_string())]
        );
        assert!(
            to.join(GPUI_LOCAL_STORAGE_MARKER).exists(),
            "the GPUI import is marked done"
        );
        assert!(
            !to.join(LOCAL_STORAGE_MARKER).exists(),
            "the Tauri script marker is untouched"
        );
        assert!(local_storage_entries(&from, &to).is_none(), "runs once");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_source_is_a_no_op() {
        let to = std::env::temp_dir().join(format!("git-cano-migrate-none-{}", std::process::id()));
        assert!(import(Path::new("/definitely/not/here"), &to).is_empty());
        assert!(!to.join(MARKER).exists());
    }
}
