//! First-run import from the Electron build: copies the user's config files out of Electron's `userData` into the Tauri data dir so
//! switching shells keeps settings, credentials, the AI config and recent repos. Copy only — the Electron files are never modified —
//! and only files the Tauri side does not have yet; a marker file makes it run once.
//!
//! Not covered here: renderer localStorage (workspace tabs, UI preferences), which Electron keeps in Chromium's LevelDB — the plan is
//! for the last Electron release to export it (see `docs/tauri-spike.md` → Phase 10).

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

/// Electron's `userData` for this app (`app.getPath('userData')` with the package name `git-cano`).
pub fn electron_user_data() -> Option<PathBuf> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from).filter(|p| !p.as_os_str().is_empty());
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
        assert!(!to.join("Cookies").exists(), "only the known config files are copied");
        assert!(from.join("auth.json").exists(), "the Electron copy is left alone");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(to.join("auth.json")).unwrap().permissions().mode() & 0o777, 0o600);
        }

        // Runs once: a later Electron change is not pulled in again.
        std::fs::write(from.join("opencode.json"), "{}").unwrap();
        assert!(import(&from, &to).is_empty());
        assert!(!to.join("opencode.json").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_source_is_a_no_op() {
        let to = std::env::temp_dir().join(format!("git-cano-migrate-none-{}", std::process::id()));
        assert!(import(Path::new("/definitely/not/here"), &to).is_empty());
        assert!(!to.join(MARKER).exists());
    }
}
