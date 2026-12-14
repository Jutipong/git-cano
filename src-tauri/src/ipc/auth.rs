//! `auth:*` channels — the mirror of `src/main/ipc/auth.ts`. Arguments and results are never logged (the dispatcher only logs the
//! channel name and error text).

use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

use super::{Args, IpcResult, ok};
use crate::auth::{self, AuthConfig};
use crate::git::remotes::ssh_test_host;
use crate::settings;
use crate::state::AppState;

pub async fn handle(app: &AppHandle, state: &AppState, channel: &str, args: &Args) -> Option<IpcResult> {
    let data_dir = settings::data_dir();
    Some(match channel {
        "auth:getConfig" => ok(auth::get_config(&data_dir)),
        "auth:saveConfig" => match args.req::<AuthConfig>(0) {
            Ok(cfg) => auth::save_config(&data_dir, cfg).and_then(ok),
            Err(e) => Err(e),
        },
        "auth:ssh:list" => ok(auth::list_ssh_keys(&data_dir)),
        "auth:ssh:generate" => {
            let passphrase = args.opt::<String>(2).ok().flatten();
            auth::generate_ssh_key(&args.str(0), &args.str(1), passphrase.as_deref()).and_then(ok)
        }
        "auth:ssh:test" => {
            let host = ssh_test_host(state.repos.active_opt().as_deref()).await;
            ok(auth::test_ssh_key(&args.str(0), &host).await)
        }
        "auth:ssh:delete" => auth::delete_ssh_key(&data_dir, &args.str(0)).and_then(ok),
        "auth:ssh:openDir" => {
            let dir = auth::ssh_dir().to_string_lossy().into_owned();
            // Electron's shell.openPath resolves with an error string ('' on success).
            ok(app
                .opener()
                .open_path(&dir, None::<&str>)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default())
        }
        "auth:github:status" => ok(auth::github_status(&data_dir)),
        "auth:github:refresh" => ok(auth::refresh_github_profile(&data_dir).await),
        "auth:github:verify" => auth::verify_github_token(&data_dir, &args.str(0)).await.and_then(ok),
        "auth:github:openTokenPage" => {
            let _ = app.opener().open_url(auth::GITHUB_TOKEN_URL, None::<&str>);
            ok(())
        }
        _ => return None,
    })
}
