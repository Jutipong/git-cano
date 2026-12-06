//! Single IPC entry point mirroring Electron's `ipcMain.handle` channels (`src/main/ipc/*`).
//!
//! The renderer calls `invoke('ipc', { channel, args })` with the exact channel names and positional arguments the Electron preload
//! uses, so slices can move over one channel at a time. Channels not ported yet return a "not implemented" error, which the
//! renderer surfaces like any other failed call.

mod ai;
mod app;
mod auth;
mod changes;
mod commits;
mod files;
mod history;
mod merge;
mod refs;
mod remotes;
pub(crate) mod repo;
mod terminal;

use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::state::AppState;

/// Positional arguments as sent by the renderer (`undefined` arrives as `null`).
pub struct Args(Vec<Value>);

impl Args {
    /// Optional argument at `index`, deserialized; missing or `null` → `None`.
    pub fn opt<T: serde::de::DeserializeOwned>(&self, index: usize) -> Result<Option<T>, String> {
        match self.0.get(index) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => serde_json::from_value(v.clone())
                .map(Some)
                .map_err(|e| format!("argument {index}: {e}")),
        }
    }

    /// String argument, empty when missing.
    pub fn str(&self, index: usize) -> String {
        self.opt::<String>(index).ok().flatten().unwrap_or_default()
    }

    /// Non-empty string argument (repo-pinned `dir` params), else `None`.
    pub fn dir(&self, index: usize) -> Option<String> {
        self.opt::<String>(index).ok().flatten().filter(|s| !s.is_empty())
    }

    /// `x === true`.
    pub fn flag(&self, index: usize) -> bool {
        self.opt::<bool>(index).ok().flatten() == Some(true)
    }

    /// Optional non-negative number (`typeof x === 'number' ? x : undefined`).
    pub fn num(&self, index: usize) -> Option<u32> {
        self.opt::<f64>(index).ok().flatten().map(|n| n.max(0.0) as u32)
    }

    /// Required argument at `index`.
    pub fn req<T: serde::de::DeserializeOwned>(&self, index: usize) -> Result<T, String> {
        self.opt(index)?.ok_or_else(|| format!("argument {index} is required"))
    }
}

pub type IpcResult = Result<Value, String>;

/// Serialize a handler's return value.
pub fn ok<T: serde::Serialize>(value: T) -> IpcResult {
    serde_json::to_value(value).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn ipc(app: AppHandle, channel: String, args: Vec<Value>) -> IpcResult {
    dispatch(&app, &channel, args).await
}

/// Answers one request channel — shared by the `ipc` command and the e2e test bridge.
pub async fn dispatch(app: &AppHandle, channel: &str, args: Vec<Value>) -> IpcResult {
    let app = app.clone();
    let channel = channel.to_string();
    let args = Args(args);
    let state = app.state::<AppState>();
    let started = std::time::Instant::now();
    // Channel names are unique across slices, so the first slice that knows the channel answers it.
    let handled = 'found: {
        macro_rules! try_slice {
            ($call:expr) => {
                if let Some(result) = $call.await {
                    break 'found Some(result);
                }
            };
        }
        if let Some(result) = terminal::handle(&app, &channel, &args) {
            break 'found Some(result);
        }
        try_slice!(repo::handle(&app, &state, &channel, &args));
        try_slice!(history::handle(&state, &channel, &args));
        try_slice!(refs::handle(&state, &channel, &args));
        try_slice!(changes::handle(&state, &channel, &args));
        try_slice!(commits::handle(&state, &channel, &args));
        try_slice!(merge::handle(&state, &channel, &args));
        try_slice!(files::handle(&state, &channel, &args));
        try_slice!(remotes::handle(&app, &state, &channel, &args));
        try_slice!(auth::handle(&app, &state, &channel, &args));
        try_slice!(ai::handle(&app, &state, &channel, &args));
        try_slice!(app::handle(&app, &state, &channel, &args));
        None
    };
    let result = handled.unwrap_or_else(|| Err(format!("Not implemented in the Tauri shell yet: {channel}")));
    match &result {
        Ok(_) => log::debug!(target: "ipc", "{channel} ok {}ms", started.elapsed().as_millis()),
        Err(e) => log::warn!(target: "ipc", "{channel} ERR {}", e.trim_end()),
    }
    result
}

#[tauri::command]
pub fn ipc_send(channel: String, args: Vec<Value>) {
    dispatch_send(&channel, &args);
}

/// Fire-and-forget channels (`app:log`).
pub fn dispatch_send(channel: &str, args: &[Value]) {
    match channel {
        "app:log" => {
            let level = args.first().and_then(Value::as_str).unwrap_or("info");
            let message = args.get(1).and_then(Value::as_str).unwrap_or("");
            match level {
                "error" => log::error!(target: "renderer", "{message}"),
                "warn" => log::warn!(target: "renderer", "{message}"),
                _ => log::info!(target: "renderer", "{message}"),
            }
        }
        other => log::warn!("unhandled ipc_send channel: {other}"),
    }
}
