use std::ops::Deref;

use ::laravel::Error as FrameworkError;
use ::laravel::axum::body::Body;
use ::laravel::axum::extract::FromRequest;
use ::laravel::http::Request;

use crate::geoip::GeoIp;
use crate::location::Location;

/// Locate the client of a request.
///
/// The address is `request.ip()`, so it already follows the framework's trusted proxy handling:
/// `X-Forwarded-For` counts only when the request came through a proxy listed in
/// `middleware.trust_proxies(..)`. Private and local clients resolve to the default location; a
/// failed lookup does too (see [`GeoIp::locate_ip_or_default`]).
///
/// # Errors
///
/// Fails when the [`GeoIp`] service cannot be resolved from the container, for example because the
/// configuration names an unknown driver.
pub async fn locate(request: &Request) -> ::laravel::Result<Location> {
    let geoip = ::laravel::resolve::<GeoIp>().await?;

    Ok(geoip.locate_ip_or_default(request.ip()).await)
}

/// Adds [`geoip`](GeoipRequest::geoip) to [`Request`].
pub trait GeoipRequest {
    /// The location of the client, see [`locate`].
    fn geoip(&self) -> impl Future<Output = ::laravel::Result<Location>> + Send;
}

impl GeoipRequest for Request {
    fn geoip(&self) -> impl Future<Output = ::laravel::Result<Location>> + Send {
        locate(self)
    }
}

/// A handler argument holding the client's [`Location`].
///
/// ```ignore
/// async fn welcome(location: ClientLocation) -> String {
///     format!("Hello from {}", location.country.as_deref().unwrap_or("somewhere"))
/// }
/// ```
///
/// The extractor reads the whole request (like `Request` does), so use it as the only
/// body-reading argument; in handlers that already take a `Request`, call
/// [`request.geoip()`](GeoipRequest::geoip) instead.
#[derive(Debug, Clone)]
pub struct ClientLocation(pub Location);

impl Deref for ClientLocation {
    type Target = Location;

    fn deref(&self) -> &Location {
        &self.0
    }
}

impl<S: Send + Sync> FromRequest<S> for ClientLocation {
    type Rejection = FrameworkError;

    async fn from_request(request: ::laravel::axum::http::Request<Body>, state: &S) -> ::laravel::Result<Self> {
        let request = Request::from_request(request, state).await?;

        Ok(Self(locate(&request).await?))
    }
}
