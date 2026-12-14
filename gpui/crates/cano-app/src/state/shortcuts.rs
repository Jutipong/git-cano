//! Keyboard shortcuts — the port of `src/renderer/src/utils/shortcuts.ts`, the single source of truth.
//! Canonical combos keep the Vue spelling (`Ctrl+Shift+ArrowDown`, `Ctrl+``); `gpui_keystroke` converts one to the
//! GPUI binding syntax (`ctrl-shift-down`) at registration time.

use std::collections::{BTreeMap, HashSet};

use crate::state::ui::{ShortcutEntry, ShortcutOverride};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShortcutPlatform {
    Mac,
    Win,
}

impl ShortcutPlatform {
    pub fn current() -> ShortcutPlatform {
        if cfg!(target_os = "macos") {
            ShortcutPlatform::Mac
        } else {
            ShortcutPlatform::Win
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CustomShortcutId {
    Fetch,
    Pull,
    Push,
    OpenRepo,
    CloneRepo,
    SearchCommits,
    Settings,
    CommandPalette,
    Terminal,
}

impl CustomShortcutId {
    pub const ALL: [CustomShortcutId; 9] = [
        CustomShortcutId::Fetch,
        CustomShortcutId::Pull,
        CustomShortcutId::Push,
        CustomShortcutId::OpenRepo,
        CustomShortcutId::CloneRepo,
        CustomShortcutId::SearchCommits,
        CustomShortcutId::Settings,
        CustomShortcutId::CommandPalette,
        CustomShortcutId::Terminal,
    ];

    pub fn id(self) -> &'static str {
        match self {
            CustomShortcutId::Fetch => "fetch",
            CustomShortcutId::Pull => "pull",
            CustomShortcutId::Push => "push",
            CustomShortcutId::OpenRepo => "openRepo",
            CustomShortcutId::CloneRepo => "cloneRepo",
            CustomShortcutId::SearchCommits => "searchCommits",
            CustomShortcutId::Settings => "settings",
            CustomShortcutId::CommandPalette => "commandPalette",
            CustomShortcutId::Terminal => "terminal",
        }
    }

    pub fn from_id(id: &str) -> Option<CustomShortcutId> {
        CustomShortcutId::ALL.iter().copied().find(|c| c.id() == id)
    }

    /// `SHORTCUT_DEFAULTS` (sync defaults included).
    pub fn default_combo(self) -> &'static str {
        match self {
            CustomShortcutId::Fetch => "Ctrl+Shift+ArrowDown",
            CustomShortcutId::Pull => "Ctrl+ArrowDown",
            CustomShortcutId::Push => "Ctrl+ArrowUp",
            CustomShortcutId::OpenRepo => "Ctrl+O",
            CustomShortcutId::CloneRepo => "Ctrl+N",
            CustomShortcutId::SearchCommits => "Ctrl+F",
            CustomShortcutId::Settings => "Ctrl+,",
            CustomShortcutId::CommandPalette => "Ctrl+P",
            CustomShortcutId::Terminal => "Ctrl+`",
        }
    }
}

/// Fixed secondary sync combos, always active alongside the customizable defaults.
pub fn sync_alias(id: CustomShortcutId) -> Option<&'static str> {
    match id {
        CustomShortcutId::Fetch => Some("Ctrl+Shift+F"),
        CustomShortcutId::Pull => Some("Ctrl+Shift+L"),
        CustomShortcutId::Push => Some("Ctrl+Shift+P"),
        _ => None,
    }
}

/// The help-table rows (`SHORTCUTS`): id, label, group, mac combos, win combos (display spellings).
pub struct ShortcutDef {
    pub id: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    pub mac: &'static [&'static str],
    pub win: &'static [&'static str],
}

pub const SHORTCUT_GROUPS: [(&str, &str); 5] = [
    ("sync", "Sync"),
    ("repo", "Repository"),
    ("terminal", "Terminal"),
    ("views", "Views"),
    ("general", "General"),
];

pub const SHORTCUTS: &[ShortcutDef] = &[
    ShortcutDef {
        id: "fetch",
        label: "Fetch",
        group: "sync",
        mac: &["Ctrl+Shift+↓", "Ctrl+Shift+F"],
        win: &["Ctrl+Shift+↓", "Ctrl+Shift+F"],
    },
    ShortcutDef {
        id: "pull",
        label: "Pull",
        group: "sync",
        mac: &["Ctrl+↓", "Ctrl+Shift+L"],
        win: &["Ctrl+↓", "Ctrl+Shift+L"],
    },
    ShortcutDef {
        id: "push",
        label: "Push",
        group: "sync",
        mac: &["Ctrl+↑", "Ctrl+Shift+P"],
        win: &["Ctrl+↑", "Ctrl+Shift+P"],
    },
    ShortcutDef {
        id: "openRepo",
        label: "Open repo",
        group: "repo",
        mac: &["Ctrl+O"],
        win: &["Ctrl+O"],
    },
    ShortcutDef {
        id: "cloneRepo",
        label: "Clone repo",
        group: "repo",
        mac: &["Ctrl+N"],
        win: &["Ctrl+N"],
    },
    ShortcutDef {
        id: "closeTab",
        label: "Close tab / terminal",
        group: "repo",
        mac: &["Ctrl+W"],
        win: &["Ctrl+W"],
    },
    ShortcutDef {
        id: "terminal",
        label: "Toggle / focus terminal",
        group: "terminal",
        mac: &["Ctrl+`"],
        win: &["Ctrl+`"],
    },
    ShortcutDef {
        id: "terminalNewTab",
        label: "New tab",
        group: "terminal",
        mac: &["Ctrl+T"],
        win: &["Ctrl+T"],
    },
    ShortcutDef {
        id: "terminalTabNext",
        label: "Next tab",
        group: "terminal",
        mac: &["Ctrl+Tab", "Alt+Shift+→"],
        win: &["Ctrl+Tab", "Alt+Shift+→"],
    },
    ShortcutDef {
        id: "terminalTabPrev",
        label: "Previous tab",
        group: "terminal",
        mac: &["Ctrl+Shift+Tab", "Alt+Shift+←"],
        win: &["Ctrl+Shift+Tab", "Alt+Shift+←"],
    },
    ShortcutDef {
        id: "terminalPaneFocus",
        label: "Move focus between panes",
        group: "terminal",
        mac: &["Alt+←", "Alt+→", "Alt+↑", "Alt+↓"],
        win: &["Alt+←", "Alt+→", "Alt+↑", "Alt+↓"],
    },
    ShortcutDef {
        id: "terminalRenameTab",
        label: "Rename tab",
        group: "terminal",
        mac: &["Alt+R"],
        win: &["Alt+R"],
    },
    ShortcutDef {
        id: "terminalFullHeight",
        label: "Full height",
        group: "terminal",
        mac: &["Alt+Enter"],
        win: &["Alt+Enter"],
    },
    ShortcutDef {
        id: "terminalClosePanel",
        label: "Close panel",
        group: "terminal",
        mac: &[],
        win: &["Alt+F4"],
    },
    ShortcutDef {
        id: "overlayFullscreen",
        label: "Fullscreen diff / preview / conflict",
        group: "views",
        mac: &["Alt+Enter"],
        win: &["Alt+Enter"],
    },
    ShortcutDef {
        id: "sidebarMini",
        label: "Toggle mini sidebar",
        group: "views",
        mac: &["Ctrl+B"],
        win: &["Ctrl+B"],
    },
    ShortcutDef {
        id: "searchCommits",
        label: "Search commits",
        group: "general",
        mac: &["⌘F"],
        win: &["Ctrl+F"],
    },
    ShortcutDef {
        id: "settings",
        label: "Open settings",
        group: "general",
        mac: &["Ctrl+,"],
        win: &["Ctrl+,"],
    },
    ShortcutDef {
        id: "commandPalette",
        label: "Command palette",
        group: "general",
        mac: &["Ctrl+P", "Shift+Shift"],
        win: &["Ctrl+P", "Shift+Shift"],
    },
    ShortcutDef {
        id: "shortcuts",
        label: "Show shortcuts",
        group: "general",
        mac: &["?"],
        win: &["?"],
    },
];

/// Fixed combos a custom shortcut must not take (`RESERVED_COMBOS`).
pub fn is_reserved(combo: &str) -> bool {
    const RESERVED: &[&str] = &[
        "Ctrl+=",
        "Ctrl+-",
        "Ctrl+0",
        "Ctrl+W",
        "Ctrl+B",
        "Ctrl+T",
        "Ctrl+Tab",
        "Ctrl+Shift+Tab",
        "Shift+Alt+ArrowLeft",
        "Shift+Alt+ArrowRight",
        "Alt+ArrowLeft",
        "Alt+ArrowRight",
        "Alt+ArrowUp",
        "Alt+ArrowDown",
        "Alt+Enter",
        "Ctrl+Shift+F",
        "Ctrl+Shift+L",
        "Ctrl+Shift+P",
    ];
    RESERVED.contains(&combo)
}

/// A valid custom combo requires Ctrl plus a main key (`isValidSyncCombo`).
pub fn is_valid_combo(combo: &str) -> bool {
    let parts: Vec<&str> = combo.split('+').collect();
    if parts.len() < 2 || parts[0] != "Ctrl" {
        return false;
    }
    let main = parts[parts.len() - 1];
    !main.is_empty() && !matches!(main, "Ctrl" | "Shift" | "Alt" | "Meta")
}

/// "Ctrl+ArrowUp" → "Ctrl+↑" for display.
pub fn format_combo(combo: &str) -> String {
    combo
        .replace("ArrowUp", "↑")
        .replace("ArrowDown", "↓")
        .replace("ArrowLeft", "←")
        .replace("ArrowRight", "→")
}

/// Canonical combo → macOS display ("Ctrl+…" → "⌘+…").
pub fn format_combo_mac(combo: &str) -> String {
    format_combo(combo).replace("Ctrl", "⌘")
}

/// Effective combo for an id: the platform override when valid and non-default, else the default.
pub fn effective_combo(
    overrides: &BTreeMap<String, ShortcutOverride>,
    id: CustomShortcutId,
    platform: ShortcutPlatform,
) -> String {
    let default = id.default_combo();
    let Some(raw) = overrides.get(id.id()) else {
        return default.to_string();
    };
    let candidate: Option<String> = match raw {
        ShortcutOverride::Legacy(combo) => Some(combo.clone()),
        ShortcutOverride::Entry(entry) => match platform {
            ShortcutPlatform::Mac => entry.mac.clone(),
            ShortcutPlatform::Win => entry.win.clone(),
        },
    };
    match candidate {
        Some(combo) if is_valid_combo(&combo) && combo != default => combo,
        _ => default.to_string(),
    }
}

/// Prunes an imported/persisted override map exactly like the Vue store's hydration guard: unknown ids go,
/// legacy strings expand to both platforms (or drop when invalid/default), invalid or default-equal platform
/// values are removed.
pub fn normalize_overrides(map: &mut BTreeMap<String, ShortcutOverride>) {
    map.retain(|id, _| CustomShortcutId::from_id(id).is_some());
    let ids: Vec<String> = map.keys().cloned().collect();
    for key in ids {
        let Some(id) = CustomShortcutId::from_id(&key) else {
            continue;
        };
        let default = id.default_combo();
        let keep = match map.get_mut(&key).expect("listed above") {
            ShortcutOverride::Legacy(combo) => {
                if is_valid_combo(combo) && combo.as_str() != default {
                    let entry = ShortcutEntry {
                        mac: Some(combo.clone()),
                        win: Some(combo.clone()),
                    };
                    map.insert(key.clone(), ShortcutOverride::Entry(entry));
                    true
                } else {
                    false
                }
            }
            ShortcutOverride::Entry(entry) => {
                for slot in [&mut entry.mac, &mut entry.win] {
                    if let Some(combo) = slot.as_deref() {
                        if !is_valid_combo(combo) || combo == default {
                            *slot = None;
                        }
                    }
                }
                !(entry.mac.is_none() && entry.win.is_none())
            }
        };
        if !keep {
            map.remove(&key);
        }
    }
}

/// Sets (or clears, when `combo` is the default) one platform's override. Returns true when the map changed.
pub fn set_override(
    map: &mut BTreeMap<String, ShortcutOverride>,
    id: CustomShortcutId,
    platform: ShortcutPlatform,
    combo: &str,
) -> bool {
    if !is_valid_combo(combo) {
        return false;
    }
    let key = id.id().to_string();
    if combo == id.default_combo() {
        return match map.get_mut(&key) {
            Some(ShortcutOverride::Entry(entry)) => {
                let slot = match platform {
                    ShortcutPlatform::Mac => &mut entry.mac,
                    ShortcutPlatform::Win => &mut entry.win,
                };
                let had = slot.take().is_some();
                if entry.mac.is_none() && entry.win.is_none() {
                    map.remove(&key);
                }
                had
            }
            Some(ShortcutOverride::Legacy(legacy)) => {
                // A legacy string covers both platforms; clearing one platform drops it only when it matches.
                if legacy == combo {
                    map.remove(&key);
                    true
                } else {
                    false
                }
            }
            None => false,
        };
    }
    let entry = match map
        .entry(key.clone())
        .or_insert_with(|| ShortcutOverride::Entry(ShortcutEntry::default()))
    {
        ShortcutOverride::Entry(entry) => entry.clone(),
        ShortcutOverride::Legacy(legacy) => ShortcutEntry {
            mac: Some(legacy.clone()),
            win: Some(legacy.clone()),
        },
    };
    let mut entry = entry;
    match platform {
        ShortcutPlatform::Mac => entry.mac = Some(combo.to_string()),
        ShortcutPlatform::Win => entry.win = Some(combo.to_string()),
    }
    let changed = map.get(&key).is_none()
        || !matches!(map.get(&key), Some(ShortcutOverride::Entry(e)) if e.mac == entry.mac && e.win == entry.win);
    map.insert(key, ShortcutOverride::Entry(entry));
    changed
}

/// True when `combo` is reserved or taken by another customizable id's effective combo.
pub fn is_taken(
    combo: &str,
    overrides: &BTreeMap<String, ShortcutOverride>,
    platform: ShortcutPlatform,
    except: Option<CustomShortcutId>,
) -> bool {
    if is_reserved(combo) {
        return true;
    }
    CustomShortcutId::ALL
        .iter()
        .any(|id| Some(*id) != except && effective_combo(overrides, *id, platform) == combo)
}

/// Canonical combo ("Ctrl+Shift+ArrowDown") → GPUI keybinding keystroke ("ctrl-shift-down").
/// Returns None for combos GPUI cannot spell (multi-char punctuation the splitter would eat).
pub fn gpui_keystroke(combo: &str) -> Option<String> {
    let parts: Vec<&str> = combo.split('+').collect();
    if parts.len() < 2 {
        return None;
    }
    let mut out: Vec<String> = Vec::new();
    for part in &parts[..parts.len() - 1] {
        match *part {
            "Ctrl" => out.push("ctrl".into()),
            "Shift" => out.push("shift".into()),
            "Alt" => out.push("alt".into()),
            "Meta" | "Cmd" => out.push("cmd".into()),
            other => out.push(other.to_ascii_lowercase()),
        }
    }
    out.push(gpui_main_key(parts[parts.len() - 1]));
    Some(out.join("-"))
}

fn gpui_main_key(main: &str) -> String {
    match main {
        "ArrowUp" => "up".into(),
        "ArrowDown" => "down".into(),
        "ArrowLeft" => "left".into(),
        "ArrowRight" => "right".into(),
        "Tab" => "tab".into(),
        "Enter" => "enter".into(),
        "Escape" => "escape".into(),
        "Space" => "space".into(),
        "Backspace" => "backspace".into(),
        other => other.to_ascii_lowercase(),
    }
}

/// The set of GPUI keystrokes bound for one customizable id (effective combo + fixed sync alias).
pub fn keystrokes_for(
    overrides: &BTreeMap<String, ShortcutOverride>,
    id: CustomShortcutId,
    platform: ShortcutPlatform,
) -> Vec<String> {
    let mut set: HashSet<String> = HashSet::new();
    if let Some(k) = gpui_keystroke(&effective_combo(overrides, id, platform)) {
        set.insert(k);
    }
    if let Some(alias) = sync_alias(id) {
        if let Some(k) = gpui_keystroke(alias) {
            set.insert(k);
        }
    }
    let mut v: Vec<String> = set.into_iter().collect();
    v.sort();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map_of(pairs: &[(&str, ShortcutOverride)]) -> BTreeMap<String, ShortcutOverride> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect()
    }

    #[test]
    fn defaults_aliases_and_reserved_match_the_vue_table() {
        assert_eq!(
            CustomShortcutId::Fetch.default_combo(),
            "Ctrl+Shift+ArrowDown"
        );
        assert_eq!(sync_alias(CustomShortcutId::Push), Some("Ctrl+Shift+P"));
        assert!(is_reserved("Ctrl+W"));
        assert!(is_reserved("Alt+Enter"));
        assert!(!is_reserved("Ctrl+O"));
        assert_eq!(SHORTCUTS.len(), 20);
        assert_eq!(SHORTCUT_GROUPS.len(), 5);
    }

    #[test]
    fn validity_and_formatting() {
        assert!(is_valid_combo("Ctrl+P"));
        assert!(is_valid_combo("Ctrl+Shift+ArrowDown"));
        assert!(!is_valid_combo("P"));
        assert!(!is_valid_combo("Ctrl+Shift"));
        assert!(!is_valid_combo("Ctrl+"));
        assert_eq!(format_combo("Ctrl+Shift+ArrowDown"), "Ctrl+Shift+↓");
        assert_eq!(format_combo_mac("Ctrl+ArrowUp"), "⌘+↑");
    }

    #[test]
    fn gpui_keystroke_spelling() {
        assert_eq!(
            gpui_keystroke("Ctrl+Shift+ArrowDown").as_deref(),
            Some("ctrl-shift-down")
        );
        assert_eq!(gpui_keystroke("Ctrl+`").as_deref(), Some("ctrl-`"));
        assert_eq!(gpui_keystroke("Ctrl+,").as_deref(), Some("ctrl-,"));
        assert_eq!(gpui_keystroke("Alt+Enter").as_deref(), Some("alt-enter"));
        assert_eq!(gpui_keystroke("Ctrl+P").as_deref(), Some("ctrl-p"));
    }

    #[test]
    fn normalize_prunes_like_the_store() {
        let mut map = map_of(&[
            ("bogus", ShortcutOverride::Legacy("Ctrl+Q".into())),
            ("push", ShortcutOverride::Legacy("Ctrl+ArrowUp".into())), // == default -> dropped
            ("pull", ShortcutOverride::Legacy("Ctrl+J".into())),       // legacy -> both platforms
            (
                "openRepo",
                ShortcutOverride::Entry(ShortcutEntry {
                    mac: Some("Ctrl+O".into()),
                    win: Some("nope".into()),
                }),
            ), // mac == default, win invalid -> whole entry dropped
        ]);
        normalize_overrides(&mut map);
        assert!(!map.contains_key("bogus"));
        assert!(!map.contains_key("push"));
        assert!(!map.contains_key("openRepo"));
        match map.get("pull") {
            Some(ShortcutOverride::Entry(e)) => {
                assert_eq!(e.mac.as_deref(), Some("Ctrl+J"));
                assert_eq!(e.win.as_deref(), Some("Ctrl+J"));
            }
            other => panic!("pull should be expanded, got {other:?}"),
        }
    }

    #[test]
    fn effective_combo_prefers_valid_override() {
        let map = map_of(&[(
            "terminal",
            ShortcutOverride::Entry(ShortcutEntry {
                mac: None,
                win: Some("Ctrl+J".into()),
            }),
        )]);
        assert_eq!(
            effective_combo(&map, CustomShortcutId::Terminal, ShortcutPlatform::Win),
            "Ctrl+J"
        );
        assert_eq!(
            effective_combo(&map, CustomShortcutId::Terminal, ShortcutPlatform::Mac),
            "Ctrl+`"
        );
        assert!(is_taken("Ctrl+J", &map, ShortcutPlatform::Win, None));
        assert!(!is_taken(
            "Ctrl+J",
            &map,
            ShortcutPlatform::Win,
            Some(CustomShortcutId::Terminal)
        ));
    }
}
