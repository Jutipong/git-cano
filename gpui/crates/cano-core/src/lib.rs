//! git-cano backend shared by the Tauri shell (`src-tauri`) and the GPUI app (`gpui/crates/cano-app`).
//!
//! Extracted from `src-tauri/src` in Phase 0 of the GPUI rewrite (see `docs/gpui.md` §5.1): every module here is
//! free of Tauri (and GPUI) types. Host-specific concerns arrive as plain values — the data directory arrives as a
//! `&Path`, watcher/terminal events leave through callbacks, and blocking work runs on `tokio::task::spawn_blocking`
//! instead of the Tauri runtime.

pub mod ai;
pub mod auth;
pub mod clone_name;
pub mod git;
pub mod logger;
pub mod migrate;
pub mod open_in;
pub mod settings;
pub mod state;
pub mod terminal;
pub mod watcher;
