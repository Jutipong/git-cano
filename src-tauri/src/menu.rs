//! Application menu — the mirror of `setupMenu()` in `src/main/index.ts`.
//!
//! - No zoom accelerators: zoom belongs to the renderer's ui store.
//! - Cmd/Ctrl+W is left to the renderer (closes the active repo tab); closing the window is Cmd/Ctrl+Shift+W.
//! - An Edit menu is required on macOS — without it Cmd+C / Cmd+V / Cmd+A never reach the webview.
//! - Window → "What's new" (emits `changelog:open`) and "About Git Cano" (opens the repository).

use tauri::menu::{Menu, MenuBuilder, MenuEvent, MenuItemBuilder, PredefinedMenuItem, SubmenuBuilder};
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_opener::OpenerExt;

const REPO_URL: &str = "https://github.com/Jutipong/git-cano";

pub fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let close_window = MenuItemBuilder::with_id("close-window", "Close Window")
        .accelerator("CmdOrCtrl+Shift+W")
        .build(app)?;
    let reload = MenuItemBuilder::with_id("reload", "Reload").accelerator("CmdOrCtrl+R").build(app)?;
    let force_reload = MenuItemBuilder::with_id("force-reload", "Force Reload")
        .accelerator("CmdOrCtrl+Shift+R")
        .build(app)?;
    let devtools = MenuItemBuilder::with_id("devtools", "Toggle Developer Tools")
        .accelerator(if cfg!(target_os = "macos") { "Alt+Cmd+I" } else { "Ctrl+Shift+I" })
        .build(app)?;
    let whats_new = MenuItemBuilder::with_id("whats-new", "What's new").build(app)?;
    let about = MenuItemBuilder::with_id("about", "About Git Cano").build(app)?;

    let mut file = SubmenuBuilder::new(app, "File").item(&close_window);
    if !cfg!(target_os = "macos") {
        // Electron's `fileMenu` role: Exit on Windows, Quit on Linux (macOS keeps Quit in the app menu).
        let label = if cfg!(windows) { "Exit" } else { "Quit" };
        file = file.separator().item(&PredefinedMenuItem::quit(app, Some(label))?);
    }
    let file = file.build()?;
    let edit = SubmenuBuilder::new(app, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;
    let view = SubmenuBuilder::new(app, "View")
        .item(&reload)
        .item(&force_reload)
        .item(&devtools)
        .separator()
        .item(&PredefinedMenuItem::fullscreen(app, None)?)
        .build()?;
    let window = SubmenuBuilder::new(app, "Window").item(&whats_new).item(&about).build()?;

    let mut menu = MenuBuilder::new(app);
    if cfg!(target_os = "macos") {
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
        menu = menu.item(&app_menu);
    }
    menu.items(&[&file, &edit, &view, &window]).build()
}

pub fn handle<R: Runtime>(app: &AppHandle<R>, event: MenuEvent) {
    let Some(window) = app.get_webview_window("main") else { return };
    match event.id().as_ref() {
        "close-window" => {
            let _ = window.close();
        }
        "reload" | "force-reload" => {
            let _ = window.eval("location.reload()");
        }
        "devtools" => {
            if window.is_devtools_open() {
                window.close_devtools();
            } else {
                window.open_devtools();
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
