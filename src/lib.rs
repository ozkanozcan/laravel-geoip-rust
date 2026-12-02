//! IP geolocation for [Laravel Rust](https://laravel.com/rust), the counterpart of `torann/geoip` and
//! `stevebauman/location`.
//!
//! The crate has two layers:
//!
//! - The **core** ([`GeoIp`], [`Location`], the drivers, [`DatabaseUpdater`]) does not depend on any
//!   framework and compiles with `--no-default-features`.
//! - The **`laravel` feature** (on by default) adds the integration in [`integration`]: a config
//!   section, the [`GeoipServiceProvider`], the framework cache adapter, a request extractor and the
//!   `geoip:update` command.
//!
//! Drivers: [`MaxMindDatabase`] (local `.mmdb`), [`MaxMindApi`] (web service), [`IpInfo`] and
//! [`IpApi`]. They form a fallback chain; results can be cached; private and local addresses
//! resolve to a configurable default location. Credentials never appear in logs, errors or `Debug`.

mod cache;
mod currency;
mod drivers;
mod error;
mod geoip;
mod ip;
mod location;
mod tls;
mod update;

#[cfg(feature = "laravel")]
pub mod integration;

pub use cache::{BoxFuture, LocationCache, MemoryCache};
pub use currency::currency_for_country;
pub use drivers::{Driver, HttpOptions, IpApi, IpInfo, MaxMindApi, MaxMindDatabase};
pub use error::{Error, Result};
pub use geoip::{CacheOptions, DefaultLocation, GeoIp, GeoIpBuilder};
pub use ip::is_public;
pub use location::Location;
pub use update::{DEFAULT_DOWNLOAD_URL, DatabaseUpdater, UpdateReport, extract_database};

/// Default endpoints of the web service drivers.
pub mod endpoints {
    /// ip-api.com (free plan, HTTP only).
    pub const IP_API: &str = "http://ip-api.com/json";
    /// ipinfo.io.
    pub const IPINFO: &str = "https://ipinfo.io";
    /// MaxMind GeoLite City web service.
    pub const MAXMIND_GEOLITE: &str = "https://geolite.info/geoip/v2.1/city";
    /// MaxMind GeoIP City Plus web service.
    pub const MAXMIND_GEOIP: &str = "https://geoip.maxmind.com/geoip/v2.1/city";
}

#[cfg(feature = "laravel")]
pub use integration::{ClientLocation, GeoipConfig, GeoipRequest, GeoipServiceProvider};
