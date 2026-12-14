//! JSON persistence for the app's own state files (`ui.json`, `workspace.json`) in the data dir.
//!
//! Writes are atomic (temp file + rename) so a crash mid-write cannot corrupt the settings. Reads tolerate a
//! missing or broken file the same way `cano-core`'s settings do. Files use the same JSON shape as the Vue
//! stores' localStorage values, so the Electron import is a straight copy (see `import_local_storage`).

use std::path::{Path, PathBuf};

use serde::{Serialize, de::DeserializeOwned};

pub fn load<T: DeserializeOwned + Default>(dir: &Path, file: &str) -> T {
    std::fs::read_to_string(dir.join(file))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save<T: Serialize>(dir: &Path, file: &str, value: &T) {
    let Ok(text) = serde_json::to_string_pretty(value) else {
        return;
    };
    let _ = std::fs::create_dir_all(dir);
    let tmp: PathBuf = dir.join(format!("{file}.tmp-{}", std::process::id()));
    if std::fs::write(&tmp, text).is_err() {
        return;
    }
    // Windows rename replaces the destination; if a reader holds the old file open this can still fail — the temp
    // file is then dropped and the previous contents stay intact (the next save retries).
    if std::fs::rename(&tmp, dir.join(file)).is_err() {
        let _ = std::fs::remove_file(tmp);
    }
}
