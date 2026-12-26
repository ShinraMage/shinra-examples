//! Trigonometry, shared across `process/`.
//!
//! A folder with no sibling `.rs` is shared by every module in its category —
//! which is the only way two stages can share code, because each stage is
//! compiled as its own crate. `orbit.rs` cannot reach into `spin.rs`, and that
//! is the point: a module is replaceable precisely because nothing links to it.
//!
//! A module is `no_std` and imports nothing, but the `se` crate it is built
//! against has the arithmetic `core` lacks, so there is nothing to write here.

pub use se::math::{cos, sin, sqrt};
