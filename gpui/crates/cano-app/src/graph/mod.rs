//! Commit graph data helpers (plan §5.9): lane palettes, per-row lane geometry, and date formatting.
//! Lane *assignment* itself lives in `cano-core` (`git::log::assign_lanes`, the port of `src/shared/lanes.ts`).

pub mod format;
pub mod geometry;
pub mod palettes;
