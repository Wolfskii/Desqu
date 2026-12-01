//! Screenbound as a reusable library: pure core, engine state machine and native platform layer.
//! The app around it is `apps/screenbound-gpui`.

pub mod bridge;
pub mod core;
pub mod engine;
pub mod migrate;
pub mod platform;

/// Version of this module crate (kept in step with the Screenbound app version).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
