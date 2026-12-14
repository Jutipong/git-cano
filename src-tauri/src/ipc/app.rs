//! `app:*` / `recent:*` channels — the mirror of `src/main/ipc/app.ts`.

use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

use super::{Args, IpcResult, ok};
use crate::settings;
use crate::state::AppState;
use crate::watcher::RepoWatcher;

pub async fn handle(app: &AppHandle, state: &AppState, channel: &str, args: &Args) -> Option<IpcResult> {
    let data_dir = settings::data_dir();
    Some(match channel {
        "app:getVersion" => ok(app.package_info().version.to_string()),
        "recent:list" => ok(settings::recent_list(&data_dir)),
        "recent:add" => (|| {
            let path: String = args.req(0)?;
            settings::recent_add(&data_dir, &path)?;
            ok(true)
        })(),
        "app:getStatusAccelerators" => ok(state.status_accelerators()),
        "app:setStatusAccelerators" => {
            state.set_status_accelerators(args.opt::<bool>(0).ok().flatten() == Some(true));
            let enabled = state.status_accelerators();
            settings::write(&data_dir, |s| s.status_accelerators = Some(enabled));
            ok(enabled)
        }
        "app:getWorktreeWatcher" => ok(state.worktree_watcher()),
        "app:setWorktreeWatcher" => {
            let enabled = args.opt::<bool>(0).ok().flatten() == Some(true);
            state.set_worktree_watcher(enabled);
            app.state::<RepoWatcher>().set_worktree_enabled(enabled);
            settings::write(&data_dir, |s| s.worktree_watcher = Some(enabled));
            ok(state.worktree_watcher())
        }
        "app:getHardwareAcceleration" => ok(settings::read(&data_dir).hardware_acceleration == Some(true)),
        "app:setHardwareAcceleration" => {
            let enabled = args.opt::<bool>(0).ok().flatten() == Some(true);
            settings::write(&data_dir, |s| s.hardware_acceleration = Some(enabled));
            ok(enabled)
        }
        "app:openExternal" => {
            let target = args.str(0).trim().to_string();
            let lower = target.to_ascii_lowercase();
            if !(lower.starts_with("http://") || lower.starts_with("https://")) {
                Err("Only http(s) links can be opened externally".into())
            } else {
                app.opener()
                    .open_url(&target, None::<&str>)
                    .map_err(|e| e.to_string())
                    .and_then(|_| ok(()))
            }
        }
        "app:openInFolder" => app
            .opener()
            .open_path(args.str(0), None::<&str>)
            .map_err(|e| e.to_string())
            .and_then(|_| ok(())),
        "app:openTerminal" => crate::open_in::open_terminal(&args.str(0)).and_then(ok),
        "app:openInVSCode" => {
            let dir = args.str(0);
            crate::open_in::open_vscode(&dir, &dir).and_then(ok)
        }
        "app:openInKiro" => {
            let dir = args.str(0);
            crate::open_in::open_kiro(&dir, &dir).and_then(ok)
        }
        "app:openInRider" => {
            let dir = args.str(0);
            crate::open_in::open_rider(&dir, &dir).and_then(ok)
        }
        "app:openInVisualStudio" => crate::open_in::open_visual_studio(&args.str(0)).and_then(ok),
        "app:getOpenInTargets" => ok(crate::open_in::open_in_targets(&args.str(0))),
        "app:openFileInEditor" => {
            let open_path = |p: &std::path::Path| app.opener().open_path(p.to_string_lossy(), None::<&str>).map_err(|e| e.to_string());
            crate::open_in::open_file_in_editor(&args.str(0), &args.str(1), &args.str(2), open_path).and_then(ok)
        }
        "app:openFileInBrowser" => crate::open_in::file_for_browser(&args.str(0), &args.str(1))
            .and_then(|p| app.opener().open_path(p.to_string_lossy(), None::<&str>).map_err(|e| e.to_string()))
            .and_then(ok),
        "app:revealInFolder" => {
            // Like Electron's revealInFolder: select the file, or open its folder when the file is gone from the worktree.
            let path = std::path::Path::new(&args.str(0)).join(args.str(1));
            let opened = if path.exists() {
                app.opener().reveal_item_in_dir(&path)
            } else {
                let folder = path.parent().unwrap_or(&path).to_string_lossy().into_owned();
                app.opener().open_path(folder, None::<&str>)
            };
            opened.map_err(|e| e.to_string()).and_then(|_| ok(()))
        }
        "app:getLastCloneRoot" => ok(settings::read(&data_dir).last_clone_root.unwrap_or_default()),
        // Not ported yet — answer like a machine without the feature so the UI stays usable.
        "update:canAuto" => ok(crate::updater::can_auto(app)),
        "update:download" => crate::updater::download(app, &app.state::<crate::updater::PendingUpdate>(), &args.str(0))
            .await
            .and_then(ok),
        "update:install" => crate::updater::install(app, &app.state::<crate::updater::PendingUpdate>()).and_then(|_| ok(true)),
        "update:openRelease" => crate::updater::open_release(app, &args.str(0)).and_then(ok),
        "app:clipboardHasImage" => ok(clipboard_has_image().await),
        _ => return None,
    })
}

/// arboard has no "is there an image" probe, so this reads the bitmap; a clipboard without one (or that cannot be opened) is `false`.
/// The read can block on the OS clipboard, so it stays off the async worker.
async fn clipboard_has_image() -> bool {
    tauri::async_runtime::spawn_blocking(|| arboard::Clipboard::new().and_then(|mut clipboard| clipboard.get_image()).is_ok())
        .await
        .unwrap_or(false)
}
