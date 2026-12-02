//! A small async cache abstraction, so lookups can be cached without tying the core to a framework.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// A boxed, sendable future, used by the object-safe [`LocationCache`] and [`crate::Driver`] traits.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Where [`crate::GeoIp`] stores finished lookups. Values are JSON strings.
///
/// With the `laravel` feature, `GeoipServiceProvider` plugs in the framework's cache. Outside the
/// framework use [`MemoryCache`] or implement this trait for Redis, a database, and so on.
pub trait LocationCache: Send + Sync {
    /// The stored value for a key, if present and not expired.
    fn get<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Option<String>>;

    /// Store a value for `ttl`.
    fn put<'a>(&'a self, key: &'a str, value: String, ttl: Duration) -> BoxFuture<'a, ()>;
}

/// An in-process cache with per-entry expiry.
#[derive(Debug, Default)]
pub struct MemoryCache {
    entries: Mutex<HashMap<String, (Instant, String)>>,
}

impl MemoryCache {
    /// An empty cache.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl LocationCache for MemoryCache {
    fn get<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Option<String>> {
        Box::pin(async move {
            let mut entries = self.entries.lock().unwrap_or_else(PoisonError::into_inner);

            match entries.get(key) {
                Some((expires, value)) if *expires > Instant::now() => Some(value.clone()),
                Some(_) => {
                    entries.remove(key);

                    None
                }
                None => None,
            }
        })
    }

    fn put<'a>(&'a self, key: &'a str, value: String, ttl: Duration) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.entries
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(key.to_owned(), (Instant::now() + ttl, value));
        })
    }
}
