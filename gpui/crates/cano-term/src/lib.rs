//! Terminal model + GPUI element for git-cano.
//!
//! `session` owns one shell (a `cano-core` PTY parsed by `alacritty_terminal`);
//! `element` is the custom GPUI element that paints the grid. The app-side
//! store (tabs per repo, panel chrome) lives in `cano-app` (`state::terminal`).

pub mod element;
pub mod session;

pub use element::{Selection, TermColors, TermElement, measure_cell};
pub use session::{GridSnapshot, TermSession};
