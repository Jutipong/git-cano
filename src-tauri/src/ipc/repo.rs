//! Repository lifecycle — the mirror of `src/main/ipc/repo.ts` + `openRepo` / `initRepo` / `closeRepo` in `src/main/git/repo.ts`.

use std::path::{Path, PathBuf};

use serde_json::json;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

use super::{Args, IpcResult, ok};
use crate::git::runner::{git, is_repo};
use crate::git::status::{RepoStatus, status_for};
use crate::settings;
use crate::state::AppState;
use crate::watcher::RepoWatcher;

enum OpenError {
    NotARepo(String),
    Other(String),
}

impl From<OpenError> for String {
    fn from(e: OpenError) -> String {
        match e {
            OpenError::NotARepo(dir) => format!("\"{dir}\" is not a git repository"),
            OpenError::Other(message) => message,
        }
    }
}

/// One git spawn on the happy path: status doubles as the is-repo check; `is_repo` only runs on failure to pick the error.
async fn open_repo(app: &AppHandle, state: &AppState, dir: &str) -> Result<RepoStatus, OpenError> {
    let (reopened, prev_active) = state.repos.begin_open(dir);
    match status_for(dir).await {
        Ok(status) => {
            app.state::<RepoWatcher>().watch(dir, state.worktree_watcher());
            if !reopened && state.status_accelerators() {
                let owned = dir.to_string();
                // Fire-and-forget: config writes must never delay the open.
                tauri::async_runtime::spawn(async move {
                    let _ = git(Path::new(&owned), &["config", "core.fsmonitor", "true"]).await;
                    let _ = git(Path::new(&owned), &["config", "core.untrackedCache", "true"]).await;
                });
            }
            log::info!(target: "repo", "{} {dir}", if reopened { "reopen" } else { "open" });
            Ok(status)
        }
        Err(error) => {
            state.repos.rollback_open(dir, reopened, prev_active);
            if is_repo(Path::new(dir)).await {
                Err(OpenError::Other(error))
            } else {
                Err(OpenError::NotARepo(dir.to_string()))
            }
        }
    }
}

async fn init_repo(app: &AppHandle, state: &AppState, dir: &str) -> Result<RepoStatus, String> {
    let target = std::path::absolute(dir).map_err(|e| e.to_string())?;
    if !target.is_dir() {
        return Err("Select an existing folder to initialize".into());
    }
    if target.parent().is_none() {
        return Err("Cannot initialize a repository at a drive root".into());
    }
    if is_repo(&target).await {
        return Err(format!("\"{}\" is already inside a Git repository", target.display()));
    }
    git(&target, &["init", "-b", "main"]).await?;
    log::info!(target: "repo", "init {}", target.display());
    Ok(open_repo(app, state, &target.to_string_lossy()).await?)
}

/// E2E only (`e2e:stubDialog` over the test bridge): every folder picker answers with this path instead of opening a dialog —
/// what the Electron suite does by replacing `dialog.showOpenDialog` in the main process.
#[cfg(feature = "e2e")]
pub static PICK_FOLDER_STUB: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

async fn pick_folder(app: &AppHandle, title: Option<&str>, start: Option<String>) -> Option<PathBuf> {
    #[cfg(feature = "e2e")]
    if let Some(stub) = PICK_FOLDER_STUB.lock().unwrap_or_else(|p| p.into_inner()).clone() {
        return Some(stub);
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut dialog = app.dialog().file();
    if let Some(title) = title {
        dialog = dialog.set_title(title);
    }
    if let Some(start) = start {
        dialog = dialog.set_directory(start);
    }
    dialog.pick_folder(move |picked| {
        let _ = tx.send(picked.and_then(|p| p.into_path().ok()));
    });
    rx.await.ok().flatten()
}

/// `repo:clone` — asks for a destination when none was given (null result on cancel), validates the folder, clones with the
/// configured credentials and opens the result.
async fn clone(app: &AppHandle, state: &AppState, args: &Args) -> IpcResult {
    let data_dir = settings::data_dir();
    let url = args.str(0).trim().to_string();
    if url.is_empty() {
        return Err("Repository URL is required".into());
    }
    let parent = match args.dir(1).map(|p| p.trim().to_string()).filter(|p| !p.is_empty()) {
        Some(p) => PathBuf::from(p),
        None => match pick_folder(app, Some("Choose destination folder"), settings::start_dir(&data_dir)).await {
            Some(p) => p,
            None => return ok(()),
        },
    };
    let mut folder = args.dir(2).map(|f| crate::clone_name::sanitize(&f)).unwrap_or_default();
    if folder.is_empty() {
        folder = crate::clone_name::extract_repo_folder_name(&url);
    }
    let error = crate::clone_name::folder_error(&folder);
    if !error.is_empty() {
        return Err(error);
    }
    let dest = parent.join(&folder);
    crate::git::remotes::clone(&url, &dest, &crate::auth::auth_git_env(&data_dir)).await?;
    let parent_str = parent.to_string_lossy().into_owned();
    settings::write(&data_dir, |s| s.last_clone_root = Some(parent_str));
    open_repo(app, state, &dest.to_string_lossy())
        .await
        .map_err(String::from)
        .and_then(ok)
}

pub async fn handle(app: &AppHandle, state: &AppState, channel: &str, args: &Args) -> Option<IpcResult> {
    let data_dir = settings::data_dir();
    Some(match channel {
        "repo:openPath" => match args.req::<String>(0) {
            Ok(dir) => open_repo(app, state, &dir).await.map_err(String::from).and_then(ok),
            Err(e) => Err(e),
        },
        "repo:init" => init_repo(app, state, &args.opt::<String>(0).ok().flatten().unwrap_or_default())
            .await
            .and_then(ok),
        "repo:pickAndOpen" => {
            let Some(dir) = pick_folder(app, None, settings::open_start_dir(&data_dir)).await else {
                return Some(ok(()));
            };
            let dir_str = dir.to_string_lossy().into_owned();
            let parent = dir.parent().map(|p| p.to_string_lossy().into_owned());
            settings::write(&data_dir, |s| s.last_open_root = parent);
            match open_repo(app, state, &dir_str).await {
                Ok(status) => ok(json!({ "kind": "opened", "status": status })),
                // Only a truly unversioned folder becomes an init offer — other failures surface as errors.
                Err(OpenError::NotARepo(_)) => ok(json!({ "kind": "needsInit", "dir": dir_str })),
                Err(other) => Err(other.into()),
            }
        }
        "repo:pickDir" => {
            let picked = pick_folder(app, Some("Choose destination folder for clone"), settings::start_dir(&data_dir)).await;
            ok(picked.map(|p| p.to_string_lossy().into_owned()))
        }
        "repo:clone" => clone(app, state, args).await,
        "repo:setActive" => args.req::<String>(0).and_then(|dir| state.repos.set_active(&dir)).and_then(|_| {
            log::info!(target: "repo", "active -> {}", state.repos.active_opt().unwrap_or_default());
            ok(())
        }),
        "repo:status" => match state.repos.active() {
            Ok(dir) => status_for(&dir).await.and_then(ok),
            Err(e) => Err(e),
        },
        "repo:close" => {
            let target = args
                .opt::<String>(0)
                .ok()
                .flatten()
                .filter(|d| !d.is_empty())
                .or_else(|| state.repos.active_opt());
            if let Some(target) = target {
                let next = state.repos.close(&target);
                app.state::<RepoWatcher>().unwatch(&target);
                // Its undo journal and remote answer must not outlive the close (a reopen re-checks).
                state.undo.forget(&target);
                state.ref_caches.forget_remote(&target);
                state.rebases.drop_entry(&target);
                log::info!(target: "repo", "close {target} — active {}", next.as_deref().unwrap_or("none"));
            }
            ok(state.repos.any_open())
        }
        _ => return None,
    })
}
