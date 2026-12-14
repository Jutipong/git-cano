//! App-level actions and their keybindings (plan §6.7): the customizable ids/bindings come from
//! `state::shortcuts` (the port of `utils/shortcuts.ts`); fixed combos mirror the Vue capture handler.

use std::collections::BTreeMap;

use gpui::{Action, App, KeyBinding, actions};

use crate::state::shortcuts::{self, CustomShortcutId, ShortcutPlatform};
use crate::state::ui::ShortcutOverride;

actions!(
    cano,
    [
        OpenRepo,
        CloneRepo,
        CloseTab,
        ToggleMiniSidebar,
        SearchCommits,
        OpenSettings,
        CommandPalette,
        ToggleTerminal,
        Fetch,
        Pull,
        Push,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        ShowShortcuts,
        FullscreenTop,
        TerminalNewTab,
        TerminalTabNext,
        TerminalTabPrev,
        TerminalPaneLeft,
        TerminalPaneRight,
        TerminalPaneUp,
        TerminalPaneDown,
        TerminalRenameTab,
        TerminalClosePanel,
        PromptSubmit,
        PromptCancel,
        ConfirmYes,
        ConfirmNo,
    ]
);

fn action_for(id: CustomShortcutId) -> Box<dyn Action> {
    match id {
        CustomShortcutId::Fetch => Box::new(Fetch),
        CustomShortcutId::Pull => Box::new(Pull),
        CustomShortcutId::Push => Box::new(Push),
        CustomShortcutId::OpenRepo => Box::new(OpenRepo),
        CustomShortcutId::CloneRepo => Box::new(CloneRepo),
        CustomShortcutId::SearchCommits => Box::new(SearchCommits),
        CustomShortcutId::Settings => Box::new(OpenSettings),
        CustomShortcutId::CommandPalette => Box::new(CommandPalette),
        CustomShortcutId::Terminal => Box::new(ToggleTerminal),
    }
}

fn bind(cx: &mut App, keystrokes: &str, action: Box<dyn Action>) {
    match KeyBinding::load(keystrokes, action, None, false, None, cx) {
        Ok(binding) => cx.bind_keys([binding]),
        Err(e) => log::warn!(target: "app", "invalid keybinding {keystrokes}: {e}"),
    }
}

fn bind_new<A: Action>(cx: &mut App, keystrokes: &'static str, action: A) {
    cx.bind_keys([KeyBinding::new(keystrokes, action, None)]);
}

/// Rebuilds the whole keymap from the overrides: GPUI only appends bindings, so a changed or reset shortcut must clear the
/// map first or its old keystroke keeps firing (the Vue store reads `getShortcut` live).
pub fn rebind_all_keys(cx: &mut App, overrides: &BTreeMap<String, ShortcutOverride>) {
    cx.clear_key_bindings();
    crate::ui::text_input::bind_keys(cx);
    bind_app_keys(cx, overrides);
}

/// Registers every app keybinding from the persisted overrides (only through `rebind_all_keys`).
fn bind_app_keys(cx: &mut App, overrides: &BTreeMap<String, ShortcutOverride>) {
    let platform = ShortcutPlatform::current();
    for id in CustomShortcutId::ALL {
        for keystroke in shortcuts::keystrokes_for(overrides, id, platform) {
            bind(cx, &keystroke, action_for(id));
        }
    }
    // Fixed combos (never customizable, never taken by the ones above).
    bind_new(cx, "ctrl-w", CloseTab);
    bind_new(cx, "ctrl-b", ToggleMiniSidebar);
    bind_new(cx, "ctrl-=", ZoomIn);
    bind_new(cx, "ctrl--", ZoomOut);
    bind_new(cx, "ctrl-0", ZoomReset);
    bind_new(cx, "alt-enter", FullscreenTop);
    bind_new(cx, "ctrl-t", TerminalNewTab);
    bind_new(cx, "ctrl-tab", TerminalTabNext);
    bind_new(cx, "ctrl-shift-tab", TerminalTabPrev);
    bind_new(cx, "alt-shift-right", TerminalTabNext);
    bind_new(cx, "alt-shift-left", TerminalTabPrev);
    bind_new(cx, "alt-left", TerminalPaneLeft);
    bind_new(cx, "alt-right", TerminalPaneRight);
    bind_new(cx, "alt-up", TerminalPaneUp);
    bind_new(cx, "alt-down", TerminalPaneDown);
    bind_new(cx, "alt-r", TerminalRenameTab);
    #[cfg(windows)]
    bind_new(cx, "alt-f4", TerminalClosePanel);
    // Modal-local keys (bound to their key contexts).
    cx.bind_keys([
        KeyBinding::new("enter", PromptSubmit, Some("PromptDialog")),
        KeyBinding::new("escape", PromptCancel, Some("PromptDialog")),
        KeyBinding::new("enter", ConfirmYes, Some("ConfirmDialog")),
        KeyBinding::new("escape", ConfirmNo, Some("ConfirmDialog")),
    ]);
    // '?' (Show shortcuts) is shift+/ on a US board; the character-based check in the root view's
    // key-down observer covers other layouts (Phase 7 polish).
    bind_new(cx, "shift-/", ShowShortcuts);
}
