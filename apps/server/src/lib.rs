#![forbid(unsafe_code)]

//! JIXIA OS Phase 1 Wave 0 server skeleton.

pub mod bootstrap_env;
pub mod config;
pub mod extract;
pub mod handlers;
pub mod middleware;
pub mod outbox_runtime;
pub mod problem;
pub mod server;

pub use config::{AppConfig, ConfigError};
pub use server::{
    init_tracing, router, serve, serve_with_shutdown, shutdown_signal, AppState, ServerError,
};
