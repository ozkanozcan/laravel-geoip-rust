use std::fmt;
use std::net::IpAddr;

use serde::Deserialize;

use super::{Driver, HttpOptions, http_client, non_empty};
use crate::cache::BoxFuture;
use crate::currency::currency_for_country;
use crate::error::{Error, Result};
use crate::location::Location;

const FIELDS: &str = "status,message,country,countryCode,region,regionName,city,zip,lat,lon,timezone,currency,query";

/// The [ip-api.com](https://ip-api.com/docs/api:json) JSON API.
///
/// Documented request: `GET {url}/{ip}?fields=...`. A paid plan sends its key as the `key` query
/// parameter on the pro host (that part of the protocol is not covered by the public docs page and
/// is unverified here); point `url` at the pro endpoint to use it.
#[derive(Clone)]
pub struct IpApi {
    client: reqwest::Client,
    url: String,
    key: Option<String>,
}

impl fmt::Debug for IpApi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IpApi")
            .field("url", &self.url)
            .field("key", &self.key.as_ref().map(|_| "<redacted>"))
            .finish_non_exhaustive()
    }
}

impl IpApi {
    /// A driver for the endpoint `url` (see [`crate::endpoints`]) with an optional paid-plan key.
    ///
    /// # Errors
    ///
    /// Fails when the HTTP client cannot be built.
    pub fn new(url: impl Into<String>, key: Option<String>, options: &HttpOptions) -> Result<Self> {
        Ok(Self {
            client: http_client(options)?,
            url: url.into().trim_end_matches('/').to_owned(),
            key: non_empty(key.as_deref()),
        })
    }

    async fn fetch(&self, ip: IpAddr) -> Result<Option<Location>> {
        let mut request = self
            .client
            .get(format!("{}/{ip}", self.url))
            .query(&[("fields", FIELDS)]);

        if let Some(key) = &self.key {
            request = request.query(&[("key", key.as_str())]);
        }

        let response = request.send().await?;
        let status = response.status();

        if !status.is_success() {
            return Err(Error::Service {
                driver: "ip_api".to_owned(),
                message: format!("HTTP {}", status.as_u16()),
            });
        }

        let body: Response = response.json().await?;

        if body.status.as_deref() != Some("success") {
            return Err(Error::Service {
                driver: "ip_api".to_owned(),
                message: body.message.unwrap_or_else(|| "lookup failed".to_owned()),
            });
        }

        let mut location = Location::new(body.query.unwrap_or_else(|| ip.to_string()));
        location.currency = non_empty(body.currency.as_deref()).or_else(|| {
            body.country_code
                .as_deref()
                .and_then(currency_for_country)
                .map(str::to_owned)
        });
        location.iso_code = non_empty(body.country_code.as_deref());
        location.country = non_empty(body.country.as_deref());
        location.city = non_empty(body.city.as_deref());
        location.state = non_empty(body.region.as_deref());
        location.state_name = non_empty(body.region_name.as_deref());
        location.postal_code = non_empty(body.zip.as_deref());
        location.lat = body.lat;
        location.lon = body.lon;
        location.timezone = non_empty(body.timezone.as_deref());
        location.driver = Some("ip_api".to_owned());

        Ok(Some(location))
    }
}

impl Driver for IpApi {
    fn name(&self) -> &str {
        "ip_api"
    }

    fn locate<'a>(&'a self, ip: IpAddr) -> BoxFuture<'a, Result<Option<Location>>> {
        Box::pin(self.fetch(ip))
    }
}

#[derive(Debug, Deserialize)]
struct Response {
    status: Option<String>,
    message: Option<String>,
    country: Option<String>,
    #[serde(rename = "countryCode")]
    country_code: Option<String>,
    region: Option<String>,
    #[serde(rename = "regionName")]
    region_name: Option<String>,
    city: Option<String>,
    zip: Option<String>,
    lat: Option<f64>,
    lon: Option<f64>,
    timezone: Option<String>,
    currency: Option<String>,
    query: Option<String>,
}
