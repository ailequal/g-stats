//! Readers for Linux `/proc` and `/sys`.
//!
//! Design rules (see `docs/architecture.md`):
//! - Parsing is done by pure functions over `&str`, unit-tested against real snapshots in
//!   `tests/fixtures/`.
//! - Samplers are stateful (they keep the previous counters to compute rates), reuse their
//!   buffers between ticks, and read everything through a [`Root`], so tests can point them
//!   at a fixture tree instead of the live system.
//! - Nothing here panics on unexpected kernel output: malformed lines are skipped and
//!   missing files become `None`.

pub mod cpu;
pub mod memory;
pub mod network;
pub mod processes;
mod root;
pub mod sensors;
pub mod system;

pub use root::{Root, read_path_into};
