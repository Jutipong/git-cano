//! git-cano Tauri shell. Mirrors the Electron main process (`src/main`): the renderer talks to it only through
//! `window.api`, which the Tauri adapter (`src/renderer/src/api/tauri.ts`) maps onto the `ipc` command and Tauri events.

mod ai;
mod auth;
#[cfg(feature = "e2e")]
mod bridge;
mod clone_name;
mod git;
mod ipc;
mod logger;
#[cfg(target_os = "macos")]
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
    // Read once: a link window must share the main window's WebView2 environment, even if the setting changes mid-session.
    let browser_args = webview2_browser_args(settings::read(app).hardware_acceleration == Some(true));
    #[cfg(windows)]
    {
        builder = builder.additional_browser_args(&browser_args);
    }
    let handle = app.clone();
    builder = builder.on_new_window(move |url, features| open_link_window(&handle, url, features, &browser_args));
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

/// `<a target="_blank">` / `window.open`: Electron (no `setWindowOpenHandler`) opens the page in a new app window of its default size
/// whose title follows the page, so this does the same instead of handing the URL to the system browser.
fn open_link_window(
    app: &tauri::AppHandle,
    url: tauri::Url,
    features: tauri::webview::NewWindowFeatures,
    browser_args: &str,
) -> tauri::webview::NewWindowResponse<tauri::Wry> {
    static OPENED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let label = format!("link-{}", OPENED.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let blank = tauri::WebviewUrl::External("about:blank".parse().expect("about:blank is a valid URL"));
    let page_sized = features.size().is_some();
    let mut builder = tauri::WebviewWindowBuilder::new(app, label, blank)
        .window_features(features)
        .title(url.as_str())
        .browser_accelerator_keys(false)
        .on_document_title_changed(|window, title| {
            let _ = window.set_title(&title);
        });
    #[cfg(windows)]
    {
        builder = builder.additional_browser_args(browser_args);
    }
    #[cfg(not(windows))]
    let _ = browser_args;
    match builder.build() {
        Ok(window) => {
            if !page_sized {
                size_outer_frame(&window, 800.0, 600.0);
            }
            tauri::webview::NewWindowResponse::Create { window }
        }
        Err(e) => {
            log::warn!(target: "app", "link window failed for {url}: {e}");
            tauri::webview::NewWindowResponse::Deny
        }
    }
}

/// Electron's default window size (800×600) is the outer frame, while Tauri only sets the inner size: measure the frame the OS
/// drew and size the inside so the outside matches.
fn size_outer_frame(window: &tauri::WebviewWindow, width: f64, height: f64) {
    let (Ok(outer), Ok(inner), Ok(scale)) = (window.outer_size(), window.inner_size(), window.scale_factor()) else { return };
    let frame_width = f64::from(outer.width.saturating_sub(inner.width));
    let frame_height = f64::from(outer.height.saturating_sub(inner.height));
    let inside = tauri::PhysicalSize::new((width * scale - frame_width).round() as u32, (height * scale - frame_height).round() as u32);
    let _ = window.set_size(inside);
}

/// WebView2 flags for the main window. Passing any flags replaces wry's defaults, so they are repeated here.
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
        .plugin(tauri_plugin_dialog::init())
        // Links with target=_blank open a link window like Electron (see open_link_window), not the system browser.
        .plugin(tauri_plugin_opener::Builder::new().open_js_links_on_click(false).build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(state::AppState::default())
        .setup(|app| {
            logger::init(app.handle());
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
            // Windows / Linux have no menu bar, like the Electron build.
            #[cfg(target_os = "macos")]
            {
                app.set_menu(menu::build(app.handle())?)?;
                app.on_menu_event(menu::handle);
            }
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
