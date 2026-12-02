//! The Laravel Rust integration, behind the `laravel` feature.
//!
//! Everything that touches the framework's API lives in this module so beta changes stay local.
//! The core ([`crate::GeoIp`], [`crate::Location`], the drivers) never depends on it.

mod cache;
mod command;
mod config;
mod provider;
mod request;

pub use config::GeoipConfig;
pub use provider::GeoipServiceProvider;
pub use request::{ClientLocation, GeoipRequest, locate};
