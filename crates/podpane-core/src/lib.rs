#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod cli_import;
pub mod diagnostics;
pub mod error;
pub mod model;
pub mod quadlet;
pub mod safety;
pub mod settings;
pub mod theme;

pub use error::CoreError;

pub const APP_NAME: &str = "Podpane";
pub const APP_ID: &str = "io.podpane.Podpane";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
