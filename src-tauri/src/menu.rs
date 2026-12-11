//! Application menu — the mirror of `setupMenu()` in `src/main/index.ts`. macOS only: Windows / Linux have no menu bar.
//!
//! - macOS must keep one: the screen-top bar always shows a menu, and without an Edit menu Cmd+C / Cmd+V / Cmd+A never reach
//!   the webview.
//! - No zoom, reload or DevTools items: zoom belongs to the renderer's ui store.
//! - Cmd+W is left to the renderer (closes the active repo tab); closing the window is Cmd+Shift+W.
//! - Window → "What's new" (emits `changelog:open`) and "About Git Cano" (opens the repository).

use tauri::menu::{Menu, MenuBuilder, MenuEvent, MenuItemBuilder, SubmenuBuilder};
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_opener::OpenerExt;

const REPO_URL: &str = "https://github.com/Jutipong/git-cano";

pub fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let close_window = MenuItemBuilder::with_id("close-window", "Close Window")
        .accelerator("Cmd+Shift+W")
        .build(app)?;
    let whats_new = MenuItemBuilder::with_id("whats-new", "What's new").build(app)?;
    let about = MenuItemBuilder::with_id("about", "About Git Cano").build(app)?;

    // Hand-written app menu without the stock About dialog (About lives in the Window menu).
    let app_menu = SubmenuBuilder::new(app, "Git Cano")
        .services()
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .quit()
        .build()?;
    let file = SubmenuBuilder::new(app, "File").item(&close_window).build()?;
    let edit = SubmenuBuilder::new(app, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;
    let view = SubmenuBuilder::new(app, "View").fullscreen().build()?;
    let window = SubmenuBuilder::new(app, "Window").item(&whats_new).item(&about).build()?;
    MenuBuilder::new(app).items(&[&app_menu, &file, &edit, &view, &window]).build()
}

pub fn handle<R: Runtime>(app: &AppHandle<R>, event: MenuEvent) {
    match event.id().as_ref() {
        "close-window" => {
            // Electron's Close role acts on the focused window (a link window included).
            let windows = app.webview_windows();
            let focused = windows.values().find(|w| w.is_focused().unwrap_or(false));
            if let Some(window) = focused.or_else(|| windows.get("main")) {
                let _ = window.close();
            }
        }
        "whats-new" => {
            let _ = app.emit("changelog:open", serde_json::json!([]));
        }
        "about" => {
            let _ = app.opener().open_url(REPO_URL, None::<&str>);
        }
        _ => {}
    }
}
