//! E2E test bridge (cargo feature `e2e`, env `GIT_CANO_E2E_BRIDGE=<port>`): a localhost WebSocket that answers the same channels as
//! the `ipc` command and forwards every main → renderer event, so Playwright can drive the real Rust backend from a WebKit page on
//! macOS (WKWebView has no automation protocol Playwright can attach to). Never compiled into release builds.
//!
//! Wire format (JSON text frames):
//! - client → server: `{ "id": 1, "channel": "repo:log", "args": [500], "send": false }`
//! - server → client: `{ "id": 1, "ok": <value> }` | `{ "id": 1, "error": "message" }` | `{ "event": "repo:changed", "payload": [...] }`
//!
//! Test-only channels: `e2e:stubDialog [path|null]` — folder pickers answer with `path` (Electron specs stub `dialog` instead).

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tauri::{AppHandle, Listener};
use tokio::net::TcpListener;
use tokio::sync::{broadcast, mpsc};
use tokio_tungstenite::tungstenite::Message;

const EVENTS: &[&str] = &[
    "repo:changed",
    "terminal:data",
    "terminal:exit",
    "update:progress",
    "update:downloaded",
    "update:error",
    "changelog:open",
];

pub fn port() -> Option<u16> {
    std::env::var("GIT_CANO_E2E_BRIDGE").ok().and_then(|p| p.parse().ok())
}

pub fn start(app: AppHandle, port: u16) {
    let (events_tx, _) = broadcast::channel::<String>(4096);
    for name in EVENTS {
        let tx = events_tx.clone();
        app.listen_any(*name, move |event| {
            let payload: Value = serde_json::from_str(event.payload()).unwrap_or(Value::Null);
            let _ = tx.send(json!({ "event": name, "payload": payload }).to_string());
        });
    }
    tauri::async_runtime::spawn(async move {
        let listener = match TcpListener::bind(("127.0.0.1", port)).await {
            Ok(l) => l,
            Err(e) => {
                log::error!(target: "bridge", "cannot bind 127.0.0.1:{port}: {e}");
                return;
            }
        };
        log::info!(target: "bridge", "listening on ws://127.0.0.1:{port}");
        while let Ok((stream, _)) = listener.accept().await {
            let (app, mut events) = (app.clone(), events_tx.subscribe());
            tauri::async_runtime::spawn(async move {
                let Ok(ws) = tokio_tungstenite::accept_async(stream).await else {
                    return;
                };
                let (mut sink, mut source) = ws.split();
                let (out_tx, mut out_rx) = mpsc::unbounded_channel::<String>();
                let writer = tauri::async_runtime::spawn(async move {
                    loop {
                        tokio::select! {
                            Some(text) = out_rx.recv() => if sink.send(Message::text(text)).await.is_err() { break },
                            Ok(text) = events.recv() => if sink.send(Message::text(text)).await.is_err() { break },
                            else => break,
                        }
                    }
                });
                while let Some(Ok(message)) = source.next().await {
                    let Message::Text(text) = message else { continue };
                    let Ok(request) = serde_json::from_str::<Value>(&text) else {
                        continue;
                    };
                    let (app, out_tx) = (app.clone(), out_tx.clone());
                    // Concurrent like the real IPC: a slow call (fetch, AI) must not block the next one.
                    tauri::async_runtime::spawn(async move {
                        let id = request["id"].clone();
                        let channel = request["channel"].as_str().unwrap_or("").to_string();
                        let args = request["args"].as_array().cloned().unwrap_or_default();
                        if channel == "e2e:stubDialog" {
                            let path = args
                                .first()
                                .and_then(Value::as_str)
                                .filter(|p| !p.is_empty())
                                .map(std::path::PathBuf::from);
                            *crate::ipc::repo::PICK_FOLDER_STUB.lock().unwrap_or_else(|p| p.into_inner()) = path;
                            let _ = out_tx.send(json!({ "id": id, "ok": true }).to_string());
                            return;
                        }
                        if request["send"].as_bool() == Some(true) {
                            crate::ipc::dispatch_send(&channel, &args);
                            return;
                        }
                        let reply = match crate::ipc::dispatch(&app, &channel, args).await {
                            Ok(value) => json!({ "id": id, "ok": value }),
                            Err(error) => json!({ "id": id, "error": error }),
                        };
                        let _ = out_tx.send(reply.to_string());
                    });
                }
                writer.abort();
            });
        }
    });
}
