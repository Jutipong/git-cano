//! `terminal:*` channels — the mirror of `src/main/ipc/terminal.ts`.

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager};

use super::{Args, IpcResult, ok};
use crate::terminal::{Emit, Terminals, shell_label};

/// The main window's stream for `terminal:data` / `terminal:exit`, set by `terminal_subscribe`. A Tauri event is delivered as a script
/// with the payload inlined, which under a long output burst left WebView2 compiling and collecting script after script (1.8 GB
/// renderer, 4 cores); a channel fetches large messages instead. One channel carries both events so an exit never overtakes the last
/// output. Without a subscriber (the e2e bridge) the events go out as plain Tauri events.
#[derive(Default)]
pub struct TerminalChannel(Mutex<Option<Channel<Value>>>);

impl TerminalChannel {
    fn current(&self) -> Option<Channel<Value>> {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
}

/// A reloaded page subscribes again and replaces the old channel, whose callback died with the page.
#[tauri::command]
pub fn terminal_subscribe(app: AppHandle, channel: Channel<Value>) {
    *app.state::<TerminalChannel>().0.lock().unwrap_or_else(|p| p.into_inner()) = Some(channel);
}

pub fn handle(app: &AppHandle, channel: &str, args: &Args) -> Option<IpcResult> {
    let terminals = app.state::<Terminals>();
    let num = |i: usize, default: f64| args.opt::<f64>(i).ok().flatten().unwrap_or(default);
    let shell = |i: usize| args.dir(i).unwrap_or_else(|| "pwsh".into());
    Some(match channel {
        "terminal:create" => {
            let handle = app.clone();
            let emit: Emit = Arc::new(move |name, payload| {
                let subscribed = handle.state::<TerminalChannel>().current();
                match subscribed {
                    Some(channel) => {
                        let _ = channel.send(json!({ "event": name, "payload": payload }));
                    }
                    None => {
                        let _ = handle.emit(name, payload);
                    }
                }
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
