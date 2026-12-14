//! Named workspaces, each with its own persisted repo-tab session — the mirror of
//! `src/renderer/src/stores/workspace.ts`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::state::persist;

pub const WORKSPACE_FILE: &str = "workspace.json";
pub const DEFAULT_WORKSPACE: &str = "Main";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorkspaceSession {
    pub paths: Vec<String>,
    #[serde(default)]
    pub active: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Workspaces {
    #[serde(skip)]
    data_dir: PathBuf,
    pub names: Vec<String>,
    pub active: String,
    pub sessions: BTreeMap<String, WorkspaceSession>,
}

impl Default for Workspaces {
    fn default() -> Self {
        Workspaces {
            data_dir: PathBuf::new(),
            names: vec![DEFAULT_WORKSPACE.to_string()],
            active: DEFAULT_WORKSPACE.to_string(),
            sessions: BTreeMap::new(),
        }
    }
}

impl Workspaces {
    pub fn load(data_dir: PathBuf) -> Workspaces {
        let mut ws: Workspaces = persist::load(&data_dir, WORKSPACE_FILE);
        ws.data_dir = data_dir;
        if ws.names.is_empty() {
            ws.names = vec![DEFAULT_WORKSPACE.to_string()];
        }
        if !ws.names.contains(&ws.active) {
            ws.active = ws.names[0].clone();
        }
        ws
    }

    pub fn save(&self) {
        if !self.data_dir.as_os_str().is_empty() {
            persist::save(&self.data_dir, WORKSPACE_FILE, self);
        }
    }

    pub fn session(&self, name: &str) -> Option<&WorkspaceSession> {
        self.sessions.get(name)
    }

    pub fn set_session(&mut self, name: &str, session: WorkspaceSession) {
        self.sessions.insert(name.to_string(), session);
        self.save();
    }

    /// Adds a workspace name (case-insensitive duplicate check, like the Vue store).
    pub fn add(&mut self, name: &str) -> Option<String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return None;
        }
        if self
            .names
            .iter()
            .any(|n| n.to_ascii_lowercase() == trimmed.to_ascii_lowercase())
        {
            return None;
        }
        self.names.push(trimmed.to_string());
        self.save();
        Some(trimmed.to_string())
    }

    pub fn select(&mut self, name: &str) {
        if self.names.iter().any(|n| n == name) {
            self.active = name.to_string();
            self.save();
        }
    }

    pub fn remove(&mut self, name: &str) -> bool {
        if !self.names.iter().any(|n| n == name) || self.names.len() <= 1 {
            return false;
        }
        self.names.retain(|n| n != name);
        self.sessions.remove(name);
        if self.active == name {
            self.active = self.names[0].clone();
        }
        self.save();
        true
    }

    pub fn rename(&mut self, old: &str, new: &str) -> Option<String> {
        let trimmed = new.trim();
        if trimmed.is_empty() || !self.names.iter().any(|n| n == old) {
            return None;
        }
        if self
            .names
            .iter()
            .any(|n| n != old && n.to_ascii_lowercase() == trimmed.to_ascii_lowercase())
        {
            return None;
        }
        for n in &mut self.names {
            if n == old {
                *n = trimmed.to_string();
            }
        }
        if let Some(session) = self.sessions.remove(old) {
            self.sessions.insert(trimmed.to_string(), session);
        }
        if self.active == old {
            self.active = trimmed.to_string();
        }
        self.save();
        Some(trimmed.to_string())
    }

    pub fn reorder(&mut self, from: usize, to: usize) {
        if from == to || from >= self.names.len() || to >= self.names.len() {
            return;
        }
        let moved = self.names.remove(from);
        self.names.insert(to, moved);
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_defaults_and_active_fallback() {
        let dir = std::env::temp_dir().join(format!("git-cano-ws-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(WORKSPACE_FILE),
            r#"{"names":["A","B"],"active":"Z","sessions":{"A":{"paths":["/r"],"active":0}}}"#,
        )
        .unwrap();
        let ws = Workspaces::load(dir.clone());
        assert_eq!(
            ws.active, "A",
            "unknown active falls back to the first workspace"
        );
        assert_eq!(ws.session("A").unwrap().paths, vec!["/r".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
