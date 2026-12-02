use std::fmt;
use std::net::IpAddr;

use serde::Deserialize;

use super::{Driver, HttpOptions, http_client, non_empty};
use crate::cache::BoxFuture;
use crate::currency::currency_for_country;
use crate::error::{Error, Result};
use crate::location::Location;

/// The [ipinfo.io](https://ipinfo.io/developers) JSON API: `GET {url}/{ip}/json`, authenticated with an
/// `Authorization: Bearer <token>` header. The answer holds `city`, `region`, `country` (ISO code),
/// `loc` (`"lat,lon"`), `postal` and `timezone`; reserved addresses answer `{"bogon": true}`.
#[derive(Clone)]
pub struct IpInfo {
    client: reqwest::Client,
    url: String,
    token: Option<String>,
}

impl fmt::Debug for IpInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IpInfo")
            .field("url", &self.url)
            .field("token", &self.token.as_ref().map(|_| "<redacted>"))
            .finish_non_exhaustive()
    }
}

impl IpInfo {
    /// A driver for the endpoint `url` (see [`crate::endpoints`]). Without a token ipinfo.io applies a
    /// small anonymous rate limit.
    ///
    /// # Errors
    ///
    /// Fails when the HTTP client cannot be built.
    pub fn new(url: impl Into<String>, token: Option<String>, options: &HttpOptions) -> Result<Self> {
        Ok(Self {
            client: http_client(options)?,
            url: url.into().trim_end_matches('/').to_owned(),
            token: non_empty(token.as_deref()),
        })
    }

    async fn fetch(&self, ip: IpAddr) -> Result<Option<Location>> {
        let mut request = self.client.get(format!("{}/{ip}/json", self.url));

        if let Some(token) = &self.token {
            request = request.bearer_auth(token);
        }

        let response = request.send().await?;
        let status = response.status();

        if status == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }

        if !status.is_success() {
            return Err(Error::Service {
                driver: "ipinfo".to_owned(),
                message: format!("HTTP {}", status.as_u16()),
            });
        }

        let body: Response = response.json().await?;

        if body.bogon == Some(true) {
            return Ok(None);
        }

        let (lat, lon) = body.loc.as_deref().and_then(parse_loc).unzip();

        let mut location = Location::new(body.ip.unwrap_or_else(|| ip.to_string()));
        location.currency = body
            .country
            .as_deref()
            .and_then(currency_for_country)
            .map(str::to_owned);
        location.iso_code = non_empty(body.country.as_deref());
        location.city = non_empty(body.city.as_deref());
        location.state_name = non_empty(body.region.as_deref());
        location.postal_code = non_empty(body.postal.as_deref());
        location.lat = lat;
        location.lon = lon;
        location.timezone = non_empty(body.timezone.as_deref());
        location.driver = Some("ipinfo".to_owned());

        Ok(Some(location))
    }
}

fn parse_loc(loc: &str) -> Option<(f64, f64)> {
    let (lat, lon) = loc.split_once(',')?;

    Some((lat.trim().parse().ok()?, lon.trim().parse().ok()?))
}

impl Driver for IpInfo {
    fn name(&self) -> &str {
        "ipinfo"
    }

    fn locate<'a>(&'a self, ip: IpAddr) -> BoxFuture<'a, Result<Option<Location>>> {
        Box::pin(self.fetch(ip))
    }
}

#[derive(Debug, Deserialize)]
struct Response {
    ip: Option<String>,
    city: Option<String>,
    region: Option<String>,
    country: Option<String>,
    loc: Option<String>,
    postal: Option<String>,
    timezone: Option<String>,
    bogon: Option<bool>,
}
