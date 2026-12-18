//! Persisted UI settings — the GPUI mirror of `src/renderer/src/stores/ui.ts` (its `persist.pick` list).
//!
//! Field names/defaults/validation mirror the Vue store exactly, including the legacy-value migrations in
//! `afterHydrate` (terminal font size 13 → 14, legacy terminal font family → the platform default, code font
//! size 11 → 14): an imported Electron `ui` value must load into the same effective settings. `normalized()`
//! applies the same guards the Vue `watchEffect`s apply after hydration.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::state::persist;
use crate::theme::ThemeName;

pub const UI_FILE: &str = "ui.json";

const REFRESH_INTERVAL_OPTIONS: [i32; 7] = [3, 5, 10, 15, 20, 24, 30];
const UPDATE_CHECK_HOURS_OPTIONS: [i32; 7] = [0, 1, 2, 4, 6, 12, 24];
const TOAST_DURATION_OPTIONS: [i32; 7] = [5, 10, 20, 30, 40, 50, 60];
const FONT_SIZE_OPTIONS: [i32; 5] = [12, 13, 14, 15, 16];
const ZOOM_OPTIONS: [i32; 8] = [70, 80, 90, 100, 110, 125, 140, 150];
const TERMINAL_FONT_SIZE_OPTIONS: [i32; 9] = [10, 11, 12, 13, 14, 15, 16, 18, 20];
const TERMINAL_MAX_TABS_OPTIONS: [i32; 3] = [6, 8, 10];

const LANE_PALETTES: [&str; 10] = [
    "vivid",
    "classic",
    "system",
    "pastel",
    "cool",
    "warm",
    "earth",
    "jewel",
    "colorblind",
    "focus",
];

/// Per-platform combo overrides for one shortcut id (legacy persisted shape is a bare combo string — see
/// `ShortcutOverride` deserialization).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ShortcutEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mac: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub win: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ShortcutOverride {
    Legacy(String),
    Entry(ShortcutEntry),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UiSettings {
    #[serde(skip)]
    data_dir: PathBuf,
    /// True while a splitter drag is in flight: saves are held (marked dirty) and flushed once on release —
    /// the equivalent of `beginPersistenceBurst`/`endPersistenceBurst` in the Vue app.
    #[serde(skip)]
    burst_active: bool,
    #[serde(skip)]
    burst_dirty: bool,

    #[serde(default = "default_theme_str")]
    pub theme: String,
    pub sidebar_width: f32,
    pub sidebar_mini: bool,
    pub right_panel_width: f32,
    pub summary_height: f32,
    pub ignored_height: f32,
    pub conflict_output_height: f32,
    pub file_view_mode: String,
    pub file_filter_mode: String,
    pub diff_view_mode: String,
    pub show_entire_file: bool,
    pub blame_lens: bool,
    pub diff_show_headers: bool,
    pub diff_wrap: bool,
    pub diff_ignore_whitespace: bool,
    pub ai_commit_mode: String,
    pub tag_push_to_origin: bool,
    pub local_changes_mode: String,
    /// Auto-refresh interval in minutes (same option values as Electron; earlier builds only labelled the
    /// same numbers as seconds, so persisted values stay valid without migration).
    pub refresh_interval: i32,
    pub update_check_hours: i32,
    pub last_seen_version: String,
    pub toast_duration_sec: i32,
    pub font_size: i32,
    pub zoom: i32,
    pub ui_font_family: String,
    pub terminal_font_size: i32,
    pub terminal_font_family: String,
    pub terminal_shell: String,
    pub terminal_max_tabs: i32,
    pub terminal_full_width: bool,
    pub terminal_background: String,
    pub terminal_background_color: String,
    pub code_font_size: i32,
    pub repo_tab_colors: BTreeMap<String, String>,
    pub sidebar_sections: SidebarSections,
    pub sidebar_section_heights: BTreeMap<String, BTreeMap<String, f32>>,
    pub commit_columns: CommitColumns,
    pub commit_date_format: String,
    pub lane_palette: String,
    pub shortcut_overrides: BTreeMap<String, ShortcutOverride>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SidebarSections {
    pub local: bool,
    pub tags: bool,
    pub remote: bool,
    pub stashes: bool,
}

impl Default for SidebarSections {
    fn default() -> Self {
        SidebarSections {
            local: true,
            tags: true,
            remote: true,
            stashes: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CommitColumns {
    pub author: bool,
    pub hash: bool,
    pub date: bool,
}

impl Default for CommitColumns {
    fn default() -> Self {
        CommitColumns {
            author: true,
            hash: false,
            date: true,
        }
    }
}

fn default_theme_str() -> String {
    "dark".to_string()
}

/// The platform default terminal font stack, mirroring `defaultTerminalFontFamily` in `utils/terminalFont.ts`.
pub fn default_terminal_font_family() -> String {
    if cfg!(target_os = "macos") {
        "'SF Mono', Menlo, 'Thonburi', monospace".to_string()
    } else {
        "'Consolas', 'Leelawadee UI', monospace".to_string()
    }
}

const LEGACY_TERMINAL_FONT_FAMILY: &str = "'Consolas', 'Leelawadee UI', monospace";

impl Default for UiSettings {
    fn default() -> Self {
        UiSettings {
            data_dir: PathBuf::new(),
            burst_active: false,
            burst_dirty: false,
            theme: default_theme_str(),
            sidebar_width: 300.0,
            sidebar_mini: false,
            right_panel_width: 360.0,
            summary_height: 140.0,
            ignored_height: 160.0,
            conflict_output_height: 38.0,
            file_view_mode: "tree".into(),
            file_filter_mode: "changed".into(),
            diff_view_mode: "compare".into(),
            show_entire_file: false,
            blame_lens: false,
            diff_show_headers: false,
            diff_wrap: false,
            diff_ignore_whitespace: false,
            ai_commit_mode: "off".into(),
            tag_push_to_origin: false,
            local_changes_mode: "stash".into(),
            refresh_interval: 5,
            update_check_hours: 2,
            last_seen_version: String::new(),
            toast_duration_sec: 10,
            font_size: 14,
            zoom: 100,
            ui_font_family: String::new(),
            terminal_font_size: 14,
            terminal_font_family: default_terminal_font_family(),
            terminal_shell: "pwsh".into(),
            terminal_max_tabs: 6,
            terminal_full_width: false,
            terminal_background: "theme".into(),
            terminal_background_color: "#1c1c26".into(),
            code_font_size: 14,
            repo_tab_colors: BTreeMap::new(),
            sidebar_sections: SidebarSections::default(),
            sidebar_section_heights: BTreeMap::new(),
            commit_columns: CommitColumns::default(),
            commit_date_format: "dd/MM/yyyy HH:mm".into(),
            lane_palette: crate::graph::palettes::DEFAULT_LANE_PALETTE.into(),
            shortcut_overrides: BTreeMap::new(),
        }
    }
}

impl UiSettings {
    /// Loads `ui.json` from `data_dir` (defaults when missing/broken) and normalizes it like the Vue store does
    /// after hydration.
    pub fn load(data_dir: PathBuf) -> UiSettings {
        let mut settings: UiSettings = persist::load(&data_dir, UI_FILE);
        settings.data_dir = data_dir;
        settings.normalized()
    }

    /// Applies the Vue store's post-hydration guards/migrations. Returns `self` for chaining.
    pub fn normalized(mut self) -> UiSettings {
        if ThemeName::from_css_name(&self.theme).is_none() {
            self.theme = default_theme_str();
        }
        if self.diff_view_mode == "hunk"
            || !["split", "inline", "compare"].contains(&self.diff_view_mode.as_str())
        {
            self.diff_view_mode = "compare".into();
        }
        if !["tree", "flat"].contains(&self.file_view_mode.as_str()) {
            self.file_view_mode = "tree".into();
        }
        if !["changed", "all"].contains(&self.file_filter_mode.as_str()) {
            self.file_filter_mode = "changed".into();
        }
        if !["off", "commit", "commit-push"].contains(&self.ai_commit_mode.as_str()) {
            self.ai_commit_mode = "off".into();
        }
        if !["keep", "stash", "discard"].contains(&self.local_changes_mode.as_str()) {
            self.local_changes_mode = "stash".into();
        }
        if !REFRESH_INTERVAL_OPTIONS.contains(&self.refresh_interval) {
            self.refresh_interval = 5;
        }
        if !UPDATE_CHECK_HOURS_OPTIONS.contains(&self.update_check_hours) {
            self.update_check_hours = 2;
        }
        if !TOAST_DURATION_OPTIONS.contains(&self.toast_duration_sec) {
            self.toast_duration_sec = 10;
        }
        if !FONT_SIZE_OPTIONS.contains(&self.font_size) {
            self.font_size = 14;
        }
        if !ZOOM_OPTIONS.contains(&self.zoom) {
            self.zoom = 100;
        }
        if self.terminal_font_size == 13 {
            // afterHydrate migration: the first shipped default (13) became 14.
            self.terminal_font_size = 14;
        } else if !TERMINAL_FONT_SIZE_OPTIONS.contains(&self.terminal_font_size) {
            self.terminal_font_size = 14;
        }
        if self.terminal_font_family.trim().is_empty() {
            self.terminal_font_family = default_terminal_font_family();
        } else if self.terminal_font_family == LEGACY_TERMINAL_FONT_FAMILY
            && cfg!(target_os = "macos")
        {
            self.terminal_font_family = default_terminal_font_family();
        }
        if !["cmd", "powershell", "pwsh"].contains(&self.terminal_shell.as_str()) {
            self.terminal_shell = "pwsh".into();
        }
        if !TERMINAL_MAX_TABS_OPTIONS.contains(&self.terminal_max_tabs) {
            self.terminal_max_tabs = 6;
        }
        if !["theme", "soft", "paper", "custom"].contains(&self.terminal_background.as_str()) {
            self.terminal_background = "theme".into();
        }
        if !is_hex_color(&self.terminal_background_color) {
            self.terminal_background_color = "#1c1c26".into();
        }
        if self.code_font_size == 11 {
            self.code_font_size = 14;
        } else if !(9..=20).contains(&self.code_font_size) {
            self.code_font_size = 14;
        }
        if !LANE_PALETTES.contains(&self.lane_palette.as_str()) {
            self.lane_palette = "vivid".into();
        }
        crate::state::shortcuts::normalize_overrides(&mut self.shortcut_overrides);
        self
    }

    pub fn theme_name(&self) -> ThemeName {
        ThemeName::from_css_name(&self.theme).unwrap_or_default()
    }

    /// Persists now, or marks dirty while a splitter burst is active (flushed by `end_burst`).
    pub fn save(&mut self) {
        if self.data_dir.as_os_str().is_empty() {
            return;
        }
        if self.burst_active {
            self.burst_dirty = true;
            return;
        }
        persist::save(&self.data_dir, UI_FILE, self);
    }

    pub fn begin_burst(&mut self) {
        self.burst_active = true;
    }

    pub fn end_burst(&mut self) {
        self.burst_active = false;
        if self.burst_dirty {
            self.burst_dirty = false;
            self.save();
        }
    }

    /// Steps the app zoom one slot through `ZOOM_OPTIONS` (`stepZoom` in the Vue store).
    pub fn step_zoom(&mut self, direction: i32) {
        let idx = ZOOM_OPTIONS
            .iter()
            .position(|z| *z == self.zoom)
            .unwrap_or(3) as i32;
        let next = (idx + direction).clamp(0, ZOOM_OPTIONS.len() as i32 - 1) as usize;
        self.zoom = ZOOM_OPTIONS[next];
        self.save();
    }

    /// Steps the terminal text size one slot (`stepTerminalFontSize` in the Vue store).
    pub fn step_terminal_font_size(&mut self, direction: i32) {
        let idx = TERMINAL_FONT_SIZE_OPTIONS
            .iter()
            .position(|z| *z == self.terminal_font_size)
            .unwrap_or(4) as i32;
        let next = (idx + direction).clamp(0, TERMINAL_FONT_SIZE_OPTIONS.len() as i32 - 1) as usize;
        self.terminal_font_size = TERMINAL_FONT_SIZE_OPTIONS[next];
        self.save();
    }
}

fn is_hex_color(value: &str) -> bool {
    // Mirrors `isHexColor` in utils/terminalSchemes.ts.
    let hex = value.strip_prefix('#').unwrap_or("");
    (hex.len() == 3 || hex.len() == 6) && hex.chars().all(|c| c.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("git-cano-ui-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn load_normalizes_like_the_vue_store() {
        let dir = temp_dir("normalize");
        std::fs::write(
            dir.join(UI_FILE),
            r#"{"theme":"bogus","fontSize":99,"diffViewMode":"hunk","terminalFontSize":13,"codeFontSize":11,"lanePalette":"nope","shortcutOverrides":{"bogus":"Ctrl+P","push":"Ctrl+Shift+P"}}"#,
        )
        .unwrap();
        let ui = UiSettings::load(dir.clone());
        assert_eq!(ui.theme, "dark");
        assert_eq!(ui.font_size, 14);
        assert_eq!(ui.diff_view_mode, "compare");
        assert_eq!(
            ui.terminal_font_size, 14,
            "legacy 13 migrates to 14 after hydration"
        );
        assert_eq!(ui.code_font_size, 14, "legacy 11 migrates to 14");
        assert_eq!(ui.lane_palette, "vivid");
        assert!(
            !ui.shortcut_overrides.contains_key("bogus"),
            "unknown shortcut ids are dropped"
        );
        assert!(ui.shortcut_overrides.contains_key("push"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn refresh_interval_keeps_existing_option_values() {
        let dir = temp_dir("refresh");
        std::fs::write(dir.join(UI_FILE), r#"{"refreshInterval":24}"#).unwrap();
        let ui = UiSettings::load(dir.clone());
        assert_eq!(ui.refresh_interval, 24, "persisted option values stay valid (now minutes)");
        std::fs::write(dir.join(UI_FILE), r#"{"refreshInterval":7}"#).unwrap();
        let ui = UiSettings::load(dir.clone());
        assert_eq!(ui.refresh_interval, 5, "unknown intervals fall back to the 5 minute default");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_and_load_round_trip_and_burst_holds_writes() {
        let dir = temp_dir("roundtrip");
        let mut ui = UiSettings::load(dir.clone());
        ui.theme = "dark".into();
        ui.save();
        let reloaded = UiSettings::load(dir.clone());
        assert_eq!(reloaded.theme, "dark");

        ui.begin_burst();
        ui.sidebar_width = 999.0;
        ui.save();
        assert_eq!(
            UiSettings::load(dir.clone()).sidebar_width,
            300.0,
            "burst holds the write"
        );
        ui.end_burst();
        assert_eq!(
            UiSettings::load(dir.clone()).sidebar_width,
            999.0,
            "burst flush writes once on release"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
