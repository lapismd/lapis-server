#![forbid(unsafe_code)]

//! Declarative workflow engine shared by the hosted server and Desktop.
//!
//! Definitions are parsed from YAML, actions run through registered
//! executors, and every run records append-only evidence with a monotonic
//! cursor. The crate is transport independent: it knows nothing of HTTP,
//! Tauri, renderers or terminal sessions.

pub mod criteria;
pub mod definition;
pub mod engine;
pub mod executor;
pub mod expr;
pub mod plugin;
pub mod render;
pub mod run;
pub mod schedule;
pub mod template;
