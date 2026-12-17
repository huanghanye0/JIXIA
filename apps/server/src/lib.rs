#![forbid(unsafe_code)]

//! JIXIA OS Phase 1 Wave 0 server skeleton.

pub mod config;
pub mod server;

pub use config::{AppConfig, ConfigError};
pub use server::{init_tracing, router, serve, serve_with_shutdown, shutdown_signal, ServerError};
