//! Git slices — the mirror of `src/main/git/*`. Everything shells out to the `git` CLI (like simple-git did), so behaviour,
//! error text and performance characteristics stay the same as the Electron build.

pub mod log;
pub mod registry;
pub mod runner;
pub mod status;

#[cfg(test)]
mod integration_tests;
