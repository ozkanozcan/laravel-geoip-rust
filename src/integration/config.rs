use std::fmt;
use std::path::PathBuf;

use ::laravel::config::Section;
use ::laravel::time::ExactDuration;

use crate::drivers::HttpOptions;
use crate::geoip::DefaultLocation;

/// The `geoip` configuration section, read from the environment (`config/geoip.php`).
///
/// Override single fields in `src/app.rs` with `config.section_mut::<GeoipConfig>().cache = false`.
#[derive(Clone, Section)]
pub struct GeoipConfig {
    /// Primary driver: `maxmind_database`, `maxmind_api`, `ipinfo` or `ip_api`.
    #[env("GEOIP_DRIVER", default = "maxmind_database")]
    pub driver: String,
    /// Drivers tried after the primary one when it fails or does not know the address, comma separated.
    #[env("GEOIP_FALLBACK", separator = ",")]
    pub fallback: Vec<String>,
    /// Path of the GeoLite2 / GeoIP2 `.mmdb` file.
    #[env("GEOIP_DATABASE_PATH", default = "storage/app/geoip/GeoLite2-City.mmdb")]
    pub database_path: String,
    /// Edition downloaded by `geoip:update`.
    #[env("GEOIP_DATABASE_EDITION", default = "GeoLite2-City")]
    pub database_edition: String,
    /// Base URL of MaxMind database downloads.
    #[env("MAXMIND_DOWNLOAD_URL", default = "https://download.maxmind.com/geoip/databases")]
    pub download_url: String,
    /// MaxMind account ID (web service and database download).
    #[env("MAXMIND_ACCOUNT_ID")]
    pub maxmind_account_id: Option<String>,
    /// MaxMind license key (web service and database download).
    #[env("MAXMIND_LICENSE_KEY")]
    pub maxmind_license_key: Option<String>,
    /// MaxMind City web service URL.
    #[env("MAXMIND_API_URL", default = "https://geolite.info/geoip/v2.1/city")]
    pub maxmind_api_url: String,
    /// ipinfo.io access token.
    #[env("IPINFO_TOKEN")]
    pub ipinfo_token: Option<String>,
    /// ipinfo.io base URL.
    #[env("IPINFO_URL", default = "https://ipinfo.io")]
    pub ipinfo_url: String,
    /// ip-api.com key (paid plans only).
    #[env("IPAPI_KEY")]
    pub ip_api_key: Option<String>,
    /// ip-api.com URL. The free plan is HTTP only.
    #[env("IPAPI_URL", default = "http://ip-api.com/json")]
    pub ip_api_url: String,
    /// Locale of place names: `en`, `de`, `es`, `fr`, `ja`, `pt-BR`, `ru` or `zh-CN`.
    #[env("GEOIP_LOCALE", default = "en")]
    pub locale: String,
    /// Cache finished lookups in the framework cache.
    #[env("GEOIP_CACHE", default = true)]
    pub cache: bool,
    /// How long a lookup stays cached.
    #[env("GEOIP_CACHE_TTL", seconds, default = 86400)]
    pub cache_ttl: ExactDuration,
    /// Request timeout of the web service drivers.
    #[env("GEOIP_TIMEOUT", seconds, default = 5)]
    pub timeout: ExactDuration,
    /// Connect timeout of the web service drivers.
    #[env("GEOIP_CONNECT_TIMEOUT", seconds, default = 3)]
    pub connect_timeout: ExactDuration,
    /// Default location: country code.
    #[env("GEOIP_DEFAULT_ISO_CODE", default = "US")]
    pub default_iso_code: String,
    /// Default location: country.
    #[env("GEOIP_DEFAULT_COUNTRY", default = "United States")]
    pub default_country: String,
    /// Default location: city.
    #[env("GEOIP_DEFAULT_CITY", default = "New Haven")]
    pub default_city: String,
    /// Default location: region code.
    #[env("GEOIP_DEFAULT_STATE", default = "CT")]
    pub default_state: String,
    /// Default location: region name.
    #[env("GEOIP_DEFAULT_STATE_NAME", default = "Connecticut")]
    pub default_state_name: String,
    /// Default location: postal code.
    #[env("GEOIP_DEFAULT_POSTAL_CODE", default = "06510")]
    pub default_postal_code: String,
    /// Default location: latitude.
    #[env("GEOIP_DEFAULT_LAT", default = 41.31)]
    pub default_lat: f64,
    /// Default location: longitude.
    #[env("GEOIP_DEFAULT_LON", default = -72.92)]
    pub default_lon: f64,
    /// Default location: time zone.
    #[env("GEOIP_DEFAULT_TIMEZONE", default = "America/New_York")]
    pub default_timezone: String,
    /// Default location: continent code.
    #[env("GEOIP_DEFAULT_CONTINENT", default = "NA")]
    pub default_continent: String,
    /// Default location: currency.
    #[env("GEOIP_DEFAULT_CURRENCY", default = "USD")]
    pub default_currency: String,
}

impl fmt::Debug for GeoipConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let secret = |value: &Option<String>| match value.as_deref() {
            Some(value) if !value.is_empty() => "<redacted>",
            _ => "<unset>",
        };

        f.debug_struct("GeoipConfig")
            .field("driver", &self.driver)
            .field("fallback", &self.fallback)
            .field("database_path", &self.database_path)
            .field("maxmind_account_id", &self.maxmind_account_id)
            .field("maxmind_license_key", &secret(&self.maxmind_license_key))
            .field("ipinfo_token", &secret(&self.ipinfo_token))
            .field("ip_api_key", &secret(&self.ip_api_key))
            .field("cache", &self.cache)
            .finish_non_exhaustive()
    }
}

impl GeoipConfig {
    /// The path of the database file as a `PathBuf`.
    #[must_use]
    pub fn database_path(&self) -> PathBuf {
        PathBuf::from(&self.database_path)
    }

    /// Timeouts for the web service drivers.
    #[must_use]
    pub fn http_options(&self) -> HttpOptions {
        HttpOptions {
            timeout: self.timeout.into(),
            connect_timeout: self.connect_timeout.into(),
        }
    }

    /// The configured default location.
    #[must_use]
    pub fn default_location(&self) -> DefaultLocation {
        DefaultLocation {
            iso_code: self.default_iso_code.clone(),
            country: self.default_country.clone(),
            city: self.default_city.clone(),
            state: self.default_state.clone(),
            state_name: self.default_state_name.clone(),
            postal_code: self.default_postal_code.clone(),
            lat: self.default_lat,
            lon: self.default_lon,
            timezone: self.default_timezone.clone(),
            continent: self.default_continent.clone(),
            currency: self.default_currency.clone(),
        }
    }

    /// The driver chain: the primary driver followed by the fallbacks, without duplicates.
    #[must_use]
    pub fn driver_chain(&self) -> Vec<String> {
        let mut chain: Vec<String> = Vec::new();

        for name in std::iter::once(self.driver.as_str()).chain(self.fallback.iter().map(String::as_str)) {
            let name = name.trim().to_ascii_lowercase();

            if !name.is_empty() && !chain.contains(&name) {
                chain.push(name);
            }
        }

        chain
    }
}
