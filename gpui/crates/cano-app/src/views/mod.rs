//! Screens of the app (plan §6).

pub mod actions;
pub mod app;
pub mod blame;
pub mod changelog;
pub mod changes;
pub mod conflict;
pub mod diff;
pub mod diffplan;
pub mod graph;
pub mod graph_settings;
pub mod highlight;
pub mod panel_layout;
pub mod history;
pub mod ops;
pub mod palette;
pub mod preview;
pub mod rebase;
pub mod reflog;
pub mod squash;
pub mod settings;
pub mod sidebar;
pub mod terminal_panel;
pub mod terminal_view;

pub use app::{RootDeps, RootView};
