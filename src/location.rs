use std::fmt;

use serde::{Deserialize, Serialize};

/// Where an IP address is, as far as a driver knows. Mirrors the PHP packages' location object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Location {
    /// The address that was looked up.
    pub ip: String,
    /// ISO 3166-1 alpha-2 country code, such as `GB`.
    pub iso_code: Option<String>,
    /// Country name.
    pub country: Option<String>,
    /// City name.
    pub city: Option<String>,
    /// Region or state code, such as `ENG`.
    pub state: Option<String>,
    /// Region or state name.
    pub state_name: Option<String>,
    /// Postal code.
    pub postal_code: Option<String>,
    /// Latitude in degrees.
    pub lat: Option<f64>,
    /// Longitude in degrees.
    pub lon: Option<f64>,
    /// IANA time zone, such as `Europe/London`.
    pub timezone: Option<String>,
    /// Continent code, such as `EU`.
    pub continent: Option<String>,
    /// ISO 4217 currency code, when the driver sent one or the country is known.
    pub currency: Option<String>,
    /// `true` when this is the configured default location, not a real lookup.
    #[serde(default)]
    pub default: bool,
    /// Name of the driver that answered, `None` for the default location.
    #[serde(default)]
    pub driver: Option<String>,
}

impl Location {
    /// An empty location for an address.
    #[must_use]
    pub fn new(ip: impl Into<String>) -> Self {
        Self {
            ip: ip.into(),
            iso_code: None,
            country: None,
            city: None,
            state: None,
            state_name: None,
            postal_code: None,
            lat: None,
            lon: None,
            timezone: None,
            continent: None,
            currency: None,
            default: false,
            driver: None,
        }
    }

    /// Whether the driver knows anything useful (a country, a city or coordinates).
    #[must_use]
    pub fn is_known(&self) -> bool {
        self.iso_code.is_some() || self.country.is_some() || self.city.is_some() || self.lat.is_some()
    }

    /// The location as a JSON object.
    #[must_use]
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let parts: Vec<&str> = [
            self.city.as_deref(),
            self.state_name.as_deref(),
            self.country.as_deref(),
        ]
        .into_iter()
        .flatten()
        .collect();

        if parts.is_empty() {
            write!(f, "{}", self.ip)
        } else {
            write!(f, "{}", parts.join(", "))
        }
    }
}
