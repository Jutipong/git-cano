//! git-cano Tauri shell. Mirrors the Electron main process (`src/main`): the renderer talks to it only through
//! `window.api`, which the Tauri adapter (`src/renderer/src/api/tauri.ts`) maps onto the `ipc` command and Tauri events.

mod ai;
mod auth;
#[cfg(feature = "e2e")]
mod bridge;
mod clone_name;
mod git;
mod ipc;
mod menu;
mod migrate;
mod open_in;
mod settings;
mod state;
mod terminal;
mod updater;
mod watcher;

pub use git::merge::{REBASE_EDITOR_FLAG, run_rebase_editor};

use tauri::Manager;

/// The main window is built here rather than auto-created from `tauri.conf.json` (`create: false`) so tests and benchmarks can seed
/// it: `GIT_CANO_E2E_SEED` (repo paths separated by the OS path-list separator) opens those repos as the `Main` workspace — the same
/// localStorage seed `tests/e2e/launch.ts` injects into the Electron build. `GIT_CANO_E2E_SCRIPT` adds extra JS for smoke tests.
fn create_main_window(app: &mut tauri::App) -> tauri::Result<()> {
    create_main_window_handle(app.handle())
}

fn create_main_window_handle(app: &tauri::AppHandle) -> tauri::Result<()> {
    let config = app.config().app.windows.first().cloned().expect("main window config");
    let mut builder = tauri::WebviewWindowBuilder::from_config(app, &config)?;
    #[cfg(windows)]
    {
        let hardware_acceleration = settings::read(app).hardware_acceleration == Some(true);
        builder = builder.additional_browser_args(&webview2_browser_args(hardware_acceleration));
    }
    if let Some(seed) = std::env::var_os("GIT_CANO_E2E_SEED") {
        let paths: Vec<String> = std::env::split_paths(&seed).map(|p| p.to_string_lossy().into_owned()).collect();
        let workspace = serde_json::json!({ "names": ["Main"], "active": "Main", "sessions": { "Main": { "paths": paths, "active": 0 } } });
        let script = format!(
            "try {{ localStorage.setItem('workspace', {}) }} catch {{}}",
            serde_json::to_string(&workspace.to_string())?
        );
        builder = builder.initialization_script(script);
    }
    // Test hook (screenshots / smoke checks): extra JS run on every page load, e.g. clicking a toolbar button.
    if let Ok(script) = std::env::var("GIT_CANO_E2E_SCRIPT") {
        builder = builder.initialization_script(script);
    }
    builder.build()?;
    Ok(())
}

/// WebView2 flags for the main window. Passing any flags replaces wry's defaults, so they are repeated here.
#[cfg_attr(not(windows), allow(dead_code))]
fn webview2_browser_args(hardware_acceleration: bool) -> String {
    let mut args = String::from("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection");
    if !hardware_acceleration {
        args.push_str(" --disable-gpu --disable-gpu-compositing");
    }
    args
}

#[cfg(test)]
mod tests {
    use super::webview2_browser_args;

    #[test]
    fn browser_args_keep_wry_defaults_and_add_gpu_flags_only_when_off() {
        let defaults = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";
        assert_eq!(webview2_browser_args(true), defaults);
        assert_eq!(
            webview2_browser_args(false),
            format!("{defaults} --disable-gpu --disable-gpu-compositing")
        );
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_log::Builder::default()
                .level(if cfg!(debug_assertions) {
                    log::LevelFilter::Debug
                } else {
                    log::LevelFilter::Info
                })
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(state::AppState::default())
        .setup(|app| {
            // First run after switching from the Electron build: bring its config files over (copy only, once). Skipped when the
            // data dir is overridden (tests must never read the user's real Electron files).
            if std::env::var_os("GIT_CANO_DATA_DIR").is_none()
                && let Some(from) = migrate::electron_user_data()
            {
                let imported = migrate::import(&from, &settings::data_dir(app.handle()));
                if !imported.is_empty() {
                    log::info!(target: "app", "imported from the Electron build: {}", imported.join(", "));
                }
            }
            let stored = settings::read(app.handle());
            let state = app.state::<state::AppState>();
            state.set_status_accelerators(stored.status_accelerators == Some(true));
            state.set_worktree_watcher(stored.worktree_watcher != Some(false));
            app.manage(watcher::RepoWatcher::new(app.handle().clone()));
            app.manage(terminal::Terminals::default());
            app.manage(updater::PendingUpdate::default());
            app.set_menu(menu::build(app.handle())?)?;
            app.on_menu_event(menu::handle);
            // E2E bridge mode: Playwright drives the backend over a WebSocket and renders the UI in its own WebKit page,
            // so no window is opened.
            #[cfg(feature = "e2e")]
            if let Some(port) = bridge::port() {
                bridge::start(app.handle().clone(), port);
                return Ok(());
            }
            create_main_window(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![ipc::ipc, ipc::ipc_send])
        .build(tauri::generate_context!())
        .expect("error while building git-cano")
        .run(|app, event| match event {
            // macOS keeps the app alive with no window (like the Electron build); the Dock icon brings the window back.
            #[cfg(target_os = "macos")]
            tauri::RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen {
                has_visible_windows: false,
                ..
            } => {
                if app.get_webview_window("main").is_none() {
                    let _ = create_main_window_handle(app);
                }
            }
            // A shell must never outlive the app.
            tauri::RunEvent::Exit => {
                if let Some(terminals) = app.try_state::<terminal::Terminals>() {
                    terminals.dispose_all();
                }
            }
            _ => {}
        });
}
