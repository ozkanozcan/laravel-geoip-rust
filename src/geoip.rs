use std::fmt;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use crate::cache::LocationCache;
use crate::drivers::Driver;
use crate::error::{Error, Result};
use crate::ip::is_public;
use crate::location::Location;

/// The location returned for private, local and reserved addresses, and used by
/// [`GeoIp::locate_or_default`] when every driver fails. The defaults match `torann/geoip`
/// (New Haven, Connecticut).
#[derive(Debug, Clone, PartialEq)]
pub struct DefaultLocation {
    /// ISO 3166-1 alpha-2 country code.
    pub iso_code: String,
    /// Country name.
    pub country: String,
    /// City name.
    pub city: String,
    /// Region code.
    pub state: String,
    /// Region name.
    pub state_name: String,
    /// Postal code.
    pub postal_code: String,
    /// Latitude.
    pub lat: f64,
    /// Longitude.
    pub lon: f64,
    /// IANA time zone.
    pub timezone: String,
    /// Continent code.
    pub continent: String,
    /// ISO 4217 currency.
    pub currency: String,
}

impl Default for DefaultLocation {
    fn default() -> Self {
        Self {
            iso_code: "US".to_owned(),
            country: "United States".to_owned(),
            city: "New Haven".to_owned(),
            state: "CT".to_owned(),
            state_name: "Connecticut".to_owned(),
            postal_code: "06510".to_owned(),
            lat: 41.31,
            lon: -72.92,
            timezone: "America/New_York".to_owned(),
            continent: "NA".to_owned(),
            currency: "USD".to_owned(),
        }
    }
}

impl DefaultLocation {
    fn to_location(&self, ip: &str) -> Location {
        Location {
            ip: ip.to_owned(),
            iso_code: Some(self.iso_code.clone()),
            country: Some(self.country.clone()),
            city: Some(self.city.clone()),
            state: Some(self.state.clone()),
            state_name: Some(self.state_name.clone()),
            postal_code: Some(self.postal_code.clone()),
            lat: Some(self.lat),
            lon: Some(self.lon),
            timezone: Some(self.timezone.clone()),
            continent: Some(self.continent.clone()),
            currency: Some(self.currency.clone()),
            default: true,
            driver: None,
        }
    }
}

/// Settings for result caching.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheOptions {
    /// How long a lookup stays cached.
    pub ttl: Duration,
}

impl Default for CacheOptions {
    fn default() -> Self {
        Self {
            ttl: Duration::from_secs(86_400),
        }
    }
}

const CACHE_PREFIX: &str = "geoip:";

/// The lookup service: an ordered chain of drivers, an optional cache and a default location.
///
/// ```no_run
/// use laravel_geoip::{GeoIp, MaxMindDatabase};
///
/// # async fn run() -> laravel_geoip::Result<()> {
/// let geoip = GeoIp::builder()
///     .driver(MaxMindDatabase::new("storage/app/geoip/GeoLite2-City.mmdb", "en"))
///     .build();
///
/// let location = geoip.locate("81.2.69.142").await?;
/// println!("{location}");
/// # Ok(()) }
/// ```
#[derive(Clone)]
pub struct GeoIp {
    drivers: Vec<Arc<dyn Driver>>,
    cache: Option<(Arc<dyn LocationCache>, CacheOptions)>,
    default: DefaultLocation,
}

impl fmt::Debug for GeoIp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GeoIp")
            .field(
                "drivers",
                &self.drivers.iter().map(|driver| driver.name()).collect::<Vec<_>>(),
            )
            .field("cached", &self.cache.is_some())
            .finish_non_exhaustive()
    }
}

impl GeoIp {
    /// Start building a lookup service.
    #[must_use]
    pub fn builder() -> GeoIpBuilder {
        GeoIpBuilder::default()
    }

    /// The default location (a copy of what private addresses resolve to).
    #[must_use]
    pub fn default_location(&self) -> &DefaultLocation {
        &self.default
    }

    /// The names of the drivers in the order they are tried.
    #[must_use]
    pub fn driver_names(&self) -> Vec<&str> {
        self.drivers.iter().map(|driver| driver.name()).collect()
    }

    /// Locate an address given as text.
    ///
    /// Private, loopback and other reserved addresses resolve to the default location without
    /// touching any driver. Otherwise the cache is consulted, then each driver in order until one
    /// answers; failing drivers are logged and skipped.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidIp`] for text that is not an address. When every driver fails, the last
    /// driver error, or [`Error::NotFound`] when they all answered "unknown".
    pub async fn locate(&self, ip: &str) -> Result<Location> {
        let address: IpAddr = ip.trim().parse().map_err(|_| Error::InvalidIp(ip.to_owned()))?;

        self.locate_ip(address).await
    }

    /// Locate a parsed address. See [`locate`](Self::locate).
    ///
    /// # Errors
    ///
    /// The last driver error, or [`Error::NotFound`] when no driver knows the address.
    pub async fn locate_ip(&self, ip: IpAddr) -> Result<Location> {
        let ip = ip.to_canonical();

        if !is_public(ip) {
            return Ok(self.default.to_location(&ip.to_string()));
        }

        let key = format!("{CACHE_PREFIX}{ip}");

        if let Some((cache, _)) = &self.cache
            && let Some(cached) = cache.get(&key).await
        {
            match serde_json::from_str::<Location>(&cached) {
                Ok(location) => return Ok(location),
                Err(error) => tracing::debug!(%error, "ignoring an unreadable GeoIP cache entry"),
            }
        }

        let mut last_error = None;

        for driver in &self.drivers {
            match driver.locate(ip).await {
                Ok(Some(location)) => {
                    self.remember(&key, &location).await;

                    return Ok(location);
                }
                Ok(None) => tracing::debug!(driver = driver.name(), %ip, "GeoIP driver does not know the address"),
                Err(error) => {
                    tracing::warn!(driver = driver.name(), %ip, %error, "GeoIP driver failed");
                    last_error = Some(error);
                }
            }
        }

        Err(last_error.unwrap_or_else(|| Error::NotFound(ip.to_string())))
    }

    /// Like [`locate`](Self::locate), but never fails: an invalid address, a failed chain or an
    /// unknown address all resolve to the default location (`Location::default == true`).
    pub async fn locate_or_default(&self, ip: &str) -> Location {
        match self.locate(ip).await {
            Ok(location) => location,
            Err(error) => {
                tracing::debug!(%error, "GeoIP lookup failed, using the default location");

                self.default.to_location(ip.trim())
            }
        }
    }

    /// Like [`locate_or_default`](Self::locate_or_default) for a parsed address.
    pub async fn locate_ip_or_default(&self, ip: IpAddr) -> Location {
        match self.locate_ip(ip).await {
            Ok(location) => location,
            Err(error) => {
                tracing::debug!(%error, "GeoIP lookup failed, using the default location");

                self.default.to_location(&ip.to_string())
            }
        }
    }

    async fn remember(&self, key: &str, location: &Location) {
        let Some((cache, options)) = &self.cache else {
            return;
        };

        if let Ok(json) = serde_json::to_string(location) {
            cache.put(key, json, options.ttl).await;
        }
    }
}

/// Builds a [`GeoIp`].
#[derive(Default)]
pub struct GeoIpBuilder {
    drivers: Vec<Arc<dyn Driver>>,
    cache: Option<(Arc<dyn LocationCache>, CacheOptions)>,
    default: DefaultLocation,
}

impl GeoIpBuilder {
    /// Append a driver to the chain. The first driver is tried first, later ones are fallbacks.
    #[must_use]
    pub fn driver(mut self, driver: impl Driver + 'static) -> Self {
        self.drivers.push(Arc::new(driver));

        self
    }

    /// Append an already shared driver to the chain.
    #[must_use]
    pub fn shared_driver(mut self, driver: Arc<dyn Driver>) -> Self {
        self.drivers.push(driver);

        self
    }

    /// Cache finished lookups with the default [`CacheOptions`].
    #[must_use]
    pub fn cache(self, cache: impl LocationCache + 'static) -> Self {
        self.cache_with(Arc::new(cache), CacheOptions::default())
    }

    /// Cache finished lookups in a shared cache with explicit options.
    #[must_use]
    pub fn cache_with(mut self, cache: Arc<dyn LocationCache>, options: CacheOptions) -> Self {
        self.cache = Some((cache, options));

        self
    }

    /// The location returned for private addresses and by the `*_or_default` methods.
    #[must_use]
    pub fn default_location(mut self, default: DefaultLocation) -> Self {
        self.default = default;

        self
    }

    /// Finish building.
    #[must_use]
    pub fn build(self) -> GeoIp {
        GeoIp {
            drivers: self.drivers,
            cache: self.cache,
            default: self.default,
        }
    }
}
