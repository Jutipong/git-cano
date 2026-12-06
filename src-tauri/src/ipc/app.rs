//! `app:*` / `recent:*` channels — the mirror of `src/main/ipc/app.ts`.

use tauri::{AppHandle, Manager};

use super::{Args, IpcResult, ok};
use crate::settings;
use crate::state::AppState;
use crate::watcher::RepoWatcher;

pub async fn handle(app: &AppHandle, state: &AppState, channel: &str, args: &Args) -> Option<IpcResult> {
    Some(match channel {
        "app:getVersion" => ok(app.package_info().version.to_string()),
        "recent:list" => ok(settings::recent_list(app)),
        "recent:add" => (|| {
            let path: String = args.req(0)?;
            settings::recent_add(app, &path)?;
            ok(true)
        })(),
        "app:getStatusAccelerators" => ok(state.status_accelerators()),
        "app:setStatusAccelerators" => {
            state.set_status_accelerators(args.opt::<bool>(0).ok().flatten() == Some(true));
            let enabled = state.status_accelerators();
            settings::write(app, |s| s.status_accelerators = Some(enabled));
            ok(enabled)
        }
        "app:getWorktreeWatcher" => ok(state.worktree_watcher()),
        "app:setWorktreeWatcher" => {
            let enabled = args.opt::<bool>(0).ok().flatten() == Some(true);
            state.set_worktree_watcher(enabled);
            app.state::<RepoWatcher>().set_worktree_enabled(enabled);
            settings::write(app, |s| s.worktree_watcher = Some(enabled));
            ok(state.worktree_watcher())
        }
        "app:getLastCloneRoot" => ok(settings::read(app).last_clone_root.unwrap_or_default()),
        // Not ported yet — answer like a machine without the feature so the UI stays usable.
        "terminal:available" => ok(false),
        "update:canAuto" => ok(false),
        "app:clipboardHasImage" => ok(false),
        _ => return None,
    })
}
