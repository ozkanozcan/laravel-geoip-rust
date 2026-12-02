use std::time::Duration;

use crate::cache::{BoxFuture, LocationCache};

/// Stores lookups in the framework's default cache store (`laravel::cache`).
///
/// Cache failures are logged and never fail a lookup. Calls must run inside the application's
/// scope, as handlers, jobs and commands do.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct FrameworkCache;

impl LocationCache for FrameworkCache {
    fn get<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Option<String>> {
        Box::pin(async move {
            match ::laravel::cache::get::<String>(key).await {
                Ok(value) => value,
                Err(error) => {
                    tracing::warn!(%error, "GeoIP cache read failed");

                    None
                }
            }
        })
    }

    fn put<'a>(&'a self, key: &'a str, value: String, ttl: Duration) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            if let Err(error) = ::laravel::cache::put(key, value, ttl).await {
                tracing::warn!(%error, "GeoIP cache write failed");
            }
        })
    }
}
