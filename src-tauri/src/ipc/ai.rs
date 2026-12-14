//! `ai:*` channels — the mirror of `src/main/ipc/ai.ts` (tokens are never logged).

use tauri::AppHandle;

use super::{Args, IpcResult, ok};
use crate::ai::{self, AiConfig};
use crate::settings;
use crate::state::AppState;

pub async fn handle(app: &AppHandle, state: &AppState, channel: &str, args: &Args) -> Option<IpcResult> {
    let data_dir = settings::data_dir();
    Some(match channel {
        "ai:getConfig" => ok(ai::get_config(&data_dir)),
        "ai:saveConfig" => match args.req::<AiConfig>(0) {
            Ok(cfg) => ai::save_config(&data_dir, cfg).and_then(ok),
            Err(e) => Err(e),
        },
        "ai:test" => {
            let version = app.package_info().version.to_string();
            ok(ai::test_connection(&version, &args.str(0), &args.str(1), &args.str(2)).await)
        }
        "ai:listModels" => ai::list_models(&data_dir, &args.str(0), &args.str(1)).await.and_then(ok),
        "ai:generateCommitMessage" => {
            // Repo-scoped (`handleSensitiveRepo`) and pinned to the repo the renderer started from.
            if let Err(e) = state.repos.active() {
                return Some(Err(e));
            }
            let pinned = args.dir(1);
            match state.repos.resolve(pinned.as_deref()) {
                Ok(dir) => {
                    let scope = if args.str(0) == "all" { "all" } else { "staged" };
                    let key = pinned.unwrap_or_else(|| "default".into());
                    let version = app.package_info().version.to_string();
                    ai::generate_commit_message(&data_dir, &version, &state.ai_calls, scope, &dir, key)
                        .await
                        .and_then(ok)
                }
                Err(e) => Err(e),
            }
        }
        "ai:cancelGenerate" => ok(state.ai_calls.cancel(&args.dir(0).unwrap_or_else(|| "default".into()))),
        _ => return None,
    })
}
