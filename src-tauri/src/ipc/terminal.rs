//! `terminal:*` channels — the mirror of `src/main/ipc/terminal.ts`.

use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager};

use super::{Args, IpcResult, ok};
use crate::terminal::{Emit, Terminals, shell_label};

pub fn handle(app: &AppHandle, channel: &str, args: &Args) -> Option<IpcResult> {
    let terminals = app.state::<Terminals>();
    let num = |i: usize, default: f64| args.opt::<f64>(i).ok().flatten().unwrap_or(default);
    let shell = |i: usize| args.dir(i).unwrap_or_else(|| "pwsh".into());
    Some(match channel {
        "terminal:create" => {
            let handle = app.clone();
            let emit: Emit = Arc::new(move |name, payload| {
                let _ = handle.emit(name, payload);
            });
            terminals
                .create(emit, &args.str(0), &args.str(1), num(2, 80.0), num(3, 24.0), &shell(4))
                .and_then(|_| ok(true))
        }
        "terminal:write" => {
            terminals.write(&args.str(0), &args.str(1));
            ok(true)
        }
        "terminal:resize" => {
            terminals.resize(&args.str(0), num(1, 0.0), num(2, 0.0));
            ok(true)
        }
        "terminal:dispose" => {
            terminals.dispose(&args.str(0));
            ok(true)
        }
        "terminal:disposeRepo" => ok(terminals.dispose_repo(&args.str(0))),
        "terminal:disposeAll" => ok(terminals.dispose_all()),
        "terminal:available" => ok(true),
        "terminal:shell" => ok(shell_label(&shell(0))),
        _ => return None,
    })
}
