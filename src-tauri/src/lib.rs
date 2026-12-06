//! git-cano Tauri shell. Mirrors the Electron main process (`src/main`): the renderer talks to it only through
//! `window.api`, which the Tauri adapter (`src/renderer/src/api/tauri.ts`) maps onto the `ipc` command and Tauri events.

mod ai;
mod auth;
mod clone_name;
mod git;
mod ipc;
mod open_in;
mod settings;
mod state;
mod terminal;
mod watcher;

pub use git::merge::{REBASE_EDITOR_FLAG, run_rebase_editor};

use tauri::Manager;

/// The main window is built here rather than auto-created from `tauri.conf.json` (`create: false`) so tests and benchmarks can seed
/// it: `GIT_CANO_E2E_SEED` (repo paths separated by the OS path-list separator) opens those repos as the `Main` workspace — the same
/// localStorage seed `tests/e2e/launch.ts` injects into the Electron build. `GIT_CANO_E2E_SCRIPT` adds extra JS for smoke tests.
fn create_main_window(app: &mut tauri::App) -> tauri::Result<()> {
    let config = app.config().app.windows.first().cloned().expect("main window config");
    let mut builder = tauri::WebviewWindowBuilder::from_config(app.handle(), &config)?;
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
        .manage(state::AppState::default())
        .setup(|app| {
            let stored = settings::read(app.handle());
            let state = app.state::<state::AppState>();
            state.set_status_accelerators(stored.status_accelerators == Some(true));
            state.set_worktree_watcher(stored.worktree_watcher != Some(false));
            app.manage(watcher::RepoWatcher::new(app.handle().clone()));
            app.manage(terminal::Terminals::default());
            create_main_window(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![ipc::ipc, ipc::ipc_send])
        .build(tauri::generate_context!())
        .expect("error while building git-cano")
        .run(|app, event| {
            // A shell must never outlive the app.
            if let tauri::RunEvent::Exit = event
                && let Some(terminals) = app.try_state::<terminal::Terminals>()
            {
                terminals.dispose_all();
            }
        });
}
