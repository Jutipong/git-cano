//! `ai:*` channels — the mirror of `src/main/ipc/ai.ts` (tokens are never logged).

use tauri::AppHandle;

use super::{Args, IpcResult, ok};
use crate::ai::{self, AiConfig};
use crate::state::AppState;

pub async fn handle(app: &AppHandle, state: &AppState, channel: &str, args: &Args) -> Option<IpcResult> {
    Some(match channel {
        "ai:getConfig" => ok(ai::get_config(app)),
        "ai:saveConfig" => match args.req::<AiConfig>(0) {
            Ok(cfg) => ai::save_config(app, cfg).and_then(ok),
            Err(e) => Err(e),
        },
        "ai:test" => ok(ai::test_connection(app, &args.str(0), &args.str(1), &args.str(2)).await),
        "ai:listModels" => ai::list_models(app, &args.str(0), &args.str(1)).await.and_then(ok),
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
                    ai::generate_commit_message(app, &state.ai_calls, scope, &dir, key)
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
