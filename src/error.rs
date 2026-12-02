//! Typed errors for lookups, drivers and database updates.

/// Result type used across the crate.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Everything that can go wrong while locating an IP address.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The text is not an IPv4 or IPv6 address.
    #[error("[{0}] is not a valid IP address")]
    InvalidIp(String),
    /// The driver or the client is not configured correctly (missing credentials, bad driver name, ...).
    #[error("GeoIP configuration error: {0}")]
    Config(String),
    /// The local MaxMind database could not be opened or read.
    #[error("GeoIP database error: {0}")]
    Database(String),
    /// The request never produced an answer (connection, timeout, TLS, invalid body).
    ///
    /// The request URL is stripped from the error because it may carry a key.
    #[error("GeoIP request failed: {0}")]
    Http(#[source] reqwest::Error),
    /// A web service answered with an error.
    #[error("GeoIP service [{driver}] answered with an error: {message}")]
    Service {
        /// Name of the driver.
        driver: String,
        /// The service's message. Never contains credentials.
        message: String,
    },
    /// No driver knows the address.
    #[error("no GeoIP driver could locate [{0}]")]
    NotFound(String),
    /// Downloading or unpacking the database failed.
    #[error("GeoIP database update failed: {0}")]
    Update(String),
}

impl From<reqwest::Error> for Error {
    fn from(error: reqwest::Error) -> Self {
        Self::Http(error.without_url())
    }
}

impl From<maxminddb::MaxMindDbError> for Error {
    fn from(error: maxminddb::MaxMindDbError) -> Self {
        Self::Database(error.to_string())
    }
}
