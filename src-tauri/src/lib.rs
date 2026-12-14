//! git-cano Tauri shell. Mirrors the Electron main process (`src/main`): the renderer talks to it only through
//! `window.api`, which the Tauri adapter (`src/renderer/src/api/tauri.ts`) maps onto the `ipc` command and Tauri events.

#[cfg(feature = "e2e")]
mod bridge;
mod fonts;
mod ipc;
#[cfg(target_os = "macos")]
mod menu;
mod updater;

// Backend lives in `cano-core` (`gpui/crates/cano-core`), shared with the GPUI app (Phase 0, docs/gpui.md §5.1).
// Re-exported at the crate root so every `crate::git::…` / `crate::settings::…` path in `ipc/*` keeps working.
pub use cano_core::{ai, auth, clone_name, git, logger, migrate, open_in, settings, state, terminal, watcher};

pub use git::merge::{REBASE_EDITOR_FLAG, run_rebase_editor};

use tauri::{Emitter, Manager};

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
    let browser_args = webview2_browser_args(settings::read(&settings::data_dir()).hardware_acceleration == Some(true));
    #[cfg(windows)]
    {
        builder = builder.additional_browser_args(&browser_args);
    }
    if let Some(script) = app.try_state::<migrate::LocalStorageSeed>().and_then(|seed| seed.0.clone()) {
        builder = builder.initialization_script(script);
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
    let window = builder.build()?;
    // Electron's width/height and min sizes are the outer frame; the config gives Tauri's inner size.
    size_outer_frame(&window, config.width, config.height);
    if let (Some(min_width), Some(min_height)) = (config.min_width, config.min_height)
        && let Some(inside) = inner_size_for_outer(&window, min_width, min_height)
    {
        let _ = window.set_min_size(Some(inside));
    }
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
    let app_name = app.package_info().name.clone();
    let builder = tauri::WebviewWindowBuilder::new(app, label, blank)
        .window_features(features)
        .title(&app_name)
        .browser_accelerator_keys(false)
        .on_document_title_changed(move |window, title| {
            // Like Electron, a page without a <title> keeps the app name; WebView2 would report the URL instead.
            let untitled = window.url().is_ok_and(|page| is_url_title(&title, &page));
            let _ = window.set_title(if untitled { &app_name } else { &title });
        });
    #[cfg(windows)]
    let builder = builder.additional_browser_args(browser_args);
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

/// Electron sizes a window by its outer frame, while Tauri only sets the inner size: measure the frame the OS drew and size the
/// inside so the outside matches.
fn size_outer_frame(window: &tauri::WebviewWindow, width: f64, height: f64) {
    if let Some(inside) = inner_size_for_outer(window, width, height) {
        let _ = window.set_size(inside);
    }
}

/// Whether a document title is only the browser's stand-in for a page without one: empty, or the page's URL with or without its scheme.
fn is_url_title(title: &str, page: &tauri::Url) -> bool {
    let full = page.as_str();
    let without_scheme = full.split_once("://").map_or(full, |(_, rest)| rest);
    title.is_empty() || title == full || title == without_scheme
}

/// The inner size (physical pixels) that gives an outer frame of `width`×`height` logical pixels.
fn inner_size_for_outer(window: &tauri::WebviewWindow, width: f64, height: f64) -> Option<tauri::PhysicalSize<u32>> {
    let (Ok(outer), Ok(inner), Ok(scale)) = (window.outer_size(), window.inner_size(), window.scale_factor()) else {
        return None;
    };
    let frame_width = f64::from(outer.width.saturating_sub(inner.width));
    let frame_height = f64::from(outer.height.saturating_sub(inner.height));
    Some(tauri::PhysicalSize::new(
        (width * scale - frame_width).round() as u32,
        (height * scale - frame_height).round() as u32,
    ))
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
            logger::init(&settings::data_dir(), &app.package_info().version.to_string());
            // First run after switching from the Electron build: bring its config files and localStorage over (copy only, once).
            if let Some(from) = migrate::source_dir() {
                let imported = migrate::import(&from, &settings::data_dir());
                if !imported.is_empty() {
                    log::info!(target: "app", "imported from the Electron build: {}", imported.join(", "));
                }
                app.manage(migrate::LocalStorageSeed(migrate::local_storage_script(
                    &from,
                    &settings::data_dir(),
                )));
            }
            let stored = settings::read(&settings::data_dir());
            let state = app.state::<state::AppState>();
            state.set_status_accelerators(stored.status_accelerators == Some(true));
            state.set_worktree_watcher(stored.worktree_watcher != Some(false));
            let watcher_handle = app.handle().clone();
            app.manage(watcher::RepoWatcher::new(
                {
                    let app_handle = watcher_handle.clone();
                    std::sync::Arc::new(move |event: watcher::WatchEvent| {
                        let _ = app_handle.emit("repo:changed", serde_json::json!([event.dir, event.source.as_str()]));
                    })
                },
                {
                    let app_handle = watcher_handle.clone();
                    std::sync::Arc::new(move |dir: &str| {
                        app_handle.state::<state::AppState>().ref_caches.forget_remote(dir);
                    })
                },
            ));
            app.manage(terminal::Terminals::default());
            app.manage(ipc::terminal::TerminalChannel::default());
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
        .invoke_handler(tauri::generate_handler![
            ipc::ipc,
            ipc::ipc_send,
            ipc::terminal::terminal_subscribe,
            fonts::font_families,
            fonts::font_faces,
            fonts::font_file
        ])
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
