use std::collections::HashMap;
use std::fmt;
use std::net::IpAddr;

use serde::Deserialize;

use super::{Driver, HttpOptions, http_client, non_empty};
use crate::cache::BoxFuture;
use crate::currency::currency_for_country;
use crate::error::{Error, Result};
use crate::location::Location;

/// The [MaxMind GeoIP web service](https://dev.maxmind.com/geoip/docs/web-services/requests/):
/// `GET {url}/{ip}` with HTTP Basic authentication (account ID as user name, license key as password).
#[derive(Clone)]
pub struct MaxMindApi {
    client: reqwest::Client,
    url: String,
    account_id: String,
    license_key: String,
    locale: String,
}

impl fmt::Debug for MaxMindApi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MaxMindApi")
            .field("url", &self.url)
            .field("account_id", &self.account_id)
            .field("license_key", &"<redacted>")
            .finish_non_exhaustive()
    }
}

impl MaxMindApi {
    /// A driver for the endpoint `url` (see [`crate::endpoints`]).
    ///
    /// # Errors
    ///
    /// Fails with [`Error::Config`] when the account ID or license key is empty, or when the HTTP
    /// client cannot be built.
    pub fn new(
        url: impl Into<String>,
        account_id: impl Into<String>,
        license_key: impl Into<String>,
        locale: impl Into<String>,
        options: &HttpOptions,
    ) -> Result<Self> {
        let account_id = account_id.into();
        let license_key = license_key.into();

        if account_id.trim().is_empty() || license_key.trim().is_empty() {
            return Err(Error::Config(
                "the MaxMind web service needs MAXMIND_ACCOUNT_ID and MAXMIND_LICENSE_KEY".to_owned(),
            ));
        }

        Ok(Self {
            client: http_client(options)?,
            url: url.into().trim_end_matches('/').to_owned(),
            account_id,
            license_key,
            locale: locale.into(),
        })
    }

    async fn fetch(&self, ip: IpAddr) -> Result<Option<Location>> {
        let response = self
            .client
            .get(format!("{}/{ip}", self.url))
            .basic_auth(&self.account_id, Some(&self.license_key))
            .header(reqwest::header::ACCEPT, "application/json")
            .send()
            .await?;
        let status = response.status();

        if status == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }

        if !status.is_success() {
            // Error bodies are `{"code": "...", "error": "..."}`; non-JSON bodies are ignored.
            let message = match response.json::<ErrorBody>().await {
                Ok(body) => format!("HTTP {} {}: {}", status.as_u16(), body.code, body.error),
                Err(_) => format!("HTTP {}", status.as_u16()),
            };

            return Err(Error::Service {
                driver: "maxmind_api".to_owned(),
                message,
            });
        }

        let body: Response = response.json().await?;
        let subdivision = body.subdivisions.first();

        let mut location = Location::new(
            body.traits
                .and_then(|traits| traits.ip_address)
                .unwrap_or_else(|| ip.to_string()),
        );
        location.iso_code = non_empty(body.country.iso_code.as_deref());
        location.country = pick(&body.country.names, &self.locale);
        location.city = pick(&body.city.names, &self.locale);
        location.state = subdivision.and_then(|s| non_empty(s.iso_code.as_deref()));
        location.state_name = subdivision.and_then(|s| pick(&s.names, &self.locale));
        location.postal_code = non_empty(body.postal.code.as_deref());
        location.lat = body.location.latitude;
        location.lon = body.location.longitude;
        location.timezone = non_empty(body.location.time_zone.as_deref());
        location.continent = non_empty(body.continent.code.as_deref());
        location.currency = location
            .iso_code
            .as_deref()
            .and_then(currency_for_country)
            .map(str::to_owned);
        location.driver = Some("maxmind_api".to_owned());

        Ok(Some(location))
    }
}

fn pick(names: &HashMap<String, String>, locale: &str) -> Option<String> {
    names
        .get(locale)
        .or_else(|| names.get("en"))
        .and_then(|name| non_empty(Some(name)))
}

impl Driver for MaxMindApi {
    fn name(&self) -> &str {
        "maxmind_api"
    }

    fn locate<'a>(&'a self, ip: IpAddr) -> BoxFuture<'a, Result<Option<Location>>> {
        Box::pin(self.fetch(ip))
    }
}

#[derive(Debug, Deserialize)]
struct ErrorBody {
    code: String,
    error: String,
}

#[derive(Debug, Default, Deserialize)]
struct Names {
    #[serde(default)]
    names: HashMap<String, String>,
}

#[derive(Debug, Default, Deserialize)]
struct Country {
    iso_code: Option<String>,
    #[serde(default)]
    names: HashMap<String, String>,
}

#[derive(Debug, Default, Deserialize)]
struct Continent {
    code: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct Subdivision {
    iso_code: Option<String>,
    #[serde(default)]
    names: HashMap<String, String>,
}

#[derive(Debug, Default, Deserialize)]
struct Postal {
    code: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct Coordinates {
    latitude: Option<f64>,
    longitude: Option<f64>,
    time_zone: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct Traits {
    ip_address: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct Response {
    #[serde(default)]
    city: Names,
    #[serde(default)]
    continent: Continent,
    #[serde(default)]
    country: Country,
    #[serde(default)]
    location: Coordinates,
    #[serde(default)]
    postal: Postal,
    #[serde(default)]
    subdivisions: Vec<Subdivision>,
    traits: Option<Traits>,
}
