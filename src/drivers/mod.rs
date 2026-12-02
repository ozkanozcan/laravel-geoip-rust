//! Lookup drivers: a local MaxMind database and three web services.

mod ip_api;
mod ipinfo;
mod maxmind_api;
mod maxmind_database;

use std::net::IpAddr;

pub use ip_api::IpApi;
pub use ipinfo::IpInfo;
pub use maxmind_api::MaxMindApi;
pub use maxmind_database::MaxMindDatabase;

use crate::cache::BoxFuture;
use crate::error::Result;
use crate::location::Location;

/// Something that can turn an IP address into a [`Location`].
///
/// `Ok(None)` means "I do not know this address"; the next driver in the chain is tried.
pub trait Driver: Send + Sync {
    /// The driver's name, as used in configuration and in [`Location::driver`].
    fn name(&self) -> &str;

    /// Look an address up.
    fn locate<'a>(&'a self, ip: IpAddr) -> BoxFuture<'a, Result<Option<Location>>>;
}

/// Options shared by the web service drivers.
#[derive(Debug, Clone)]
pub struct HttpOptions {
    /// Total request timeout.
    pub timeout: std::time::Duration,
    /// Connect timeout.
    pub connect_timeout: std::time::Duration,
}

impl Default for HttpOptions {
    fn default() -> Self {
        Self {
            timeout: std::time::Duration::from_secs(5),
            connect_timeout: std::time::Duration::from_secs(3),
        }
    }
}

pub(crate) fn http_client(options: &HttpOptions) -> Result<reqwest::Client> {
    crate::tls::install();

    reqwest::Client::builder()
        .timeout(options.timeout)
        .connect_timeout(options.connect_timeout)
        .user_agent(concat!("laravel-geoip/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| crate::Error::Config(error.without_url().to_string()))
}

pub(crate) fn non_empty(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}
