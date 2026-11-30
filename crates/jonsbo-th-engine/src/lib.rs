//! Sampling engine, HID display and sensor backends for Jonsbo TH.
//!
//! Workspace-internal: the application owns the thread and the lifecycle; this crate has no
//! global state and spawns nothing.

pub mod device;
pub mod engine;
pub mod factory;
pub mod source;
