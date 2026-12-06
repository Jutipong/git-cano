//! Git slices — the mirror of `src/main/git/*`. Everything shells out to the `git` CLI (like simple-git did), so behaviour,
//! error text and performance characteristics stay the same as the Electron build.

pub mod branches;
pub mod changes;
pub mod commits;
pub mod diff;
pub mod files;
pub mod log;
pub mod merge;
pub mod refs;
pub mod registry;
pub mod remotes;
pub mod runner;
pub mod status;
pub mod util;

#[cfg(test)]
mod integration_tests;
