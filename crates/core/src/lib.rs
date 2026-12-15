//! Deterministic core for `savant-verify`.
//!
//! This crate is deliberately pure: no filesystem, network, threads, clocks or
//! randomness. The same code runs in the native CLI and in WebAssembly.

pub mod absence;
pub mod absence_render;
pub mod bundle;
pub mod mode;
pub mod prompt;
pub mod render;
pub mod repair;
pub mod replay;
pub mod response;
pub mod sanitize;
pub mod verify;
