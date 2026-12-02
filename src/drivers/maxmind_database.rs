use std::fmt;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use maxminddb::{Reader, geoip2};

use super::{Driver, non_empty};
use crate::cache::BoxFuture;
use crate::currency::currency_for_country;
use crate::error::{Error, Result};
use crate::location::Location;

type Loaded = (SystemTime, Arc<Reader<Vec<u8>>>);

/// A local MaxMind GeoLite2 / GeoIP2 City (or Country) `.mmdb` file, read with the `maxminddb` crate.
///
/// The file is opened on first use and reopened when its modification time changes, so a
/// `geoip:update` while the application runs takes effect without a restart. Lookups are in-memory
/// and do not block on I/O except for the reload itself.
pub struct MaxMindDatabase {
    path: PathBuf,
    locale: String,
    state: Mutex<Option<Loaded>>,
}

impl fmt::Debug for MaxMindDatabase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MaxMindDatabase")
            .field("path", &self.path)
            .field("locale", &self.locale)
            .finish_non_exhaustive()
    }
}

impl MaxMindDatabase {
    /// A driver for the database at `path`, with names in `locale` (`en`, `de`, `es`, `fr`, `ja`,
    /// `pt-BR`, `ru` or `zh-CN`; English when the database lacks the locale).
    #[must_use]
    pub fn new(path: impl Into<PathBuf>, locale: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            locale: locale.into(),
            state: Mutex::new(None),
        }
    }

    /// The database file this driver reads.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn reader(&self) -> Result<Arc<Reader<Vec<u8>>>> {
        let modified = std::fs::metadata(&self.path)
            .and_then(|metadata| metadata.modified())
            .map_err(|error| {
                Error::Database(format!(
                    "cannot read [{}]: {error}. Run `geoip:update` to download it",
                    self.path.display()
                ))
            })?;

        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);

        if let Some((loaded, reader)) = state.as_ref()
            && *loaded == modified
        {
            return Ok(Arc::clone(reader));
        }

        let reader = Arc::new(Reader::open_readfile(&self.path)?);
        *state = Some((modified, Arc::clone(&reader)));

        Ok(reader)
    }

    fn lookup(&self, ip: IpAddr) -> Result<Option<Location>> {
        let reader = self.reader()?;
        let result = reader.lookup(ip)?;

        let Some(record) = result.decode::<geoip2::City>()? else {
            return Ok(None);
        };

        let locale = self.locale.as_str();
        let subdivision = record.subdivisions.first();

        let mut location = Location::new(ip.to_string());
        location.iso_code = non_empty(record.country.iso_code);
        location.country = name(&record.country.names, locale);
        location.city = name(&record.city.names, locale);
        location.state = subdivision.and_then(|s| non_empty(s.iso_code));
        location.state_name = subdivision.and_then(|s| name(&s.names, locale));
        location.postal_code = non_empty(record.postal.code);
        location.lat = record.location.latitude;
        location.lon = record.location.longitude;
        location.timezone = non_empty(record.location.time_zone);
        location.continent = non_empty(record.continent.code);
        location.currency = location
            .iso_code
            .as_deref()
            .and_then(currency_for_country)
            .map(str::to_owned);
        location.driver = Some("maxmind_database".to_owned());

        Ok(location.is_known().then_some(location))
    }
}

fn name(names: &geoip2::Names<'_>, locale: &str) -> Option<String> {
    let localized = match locale {
        "de" => names.german,
        "es" => names.spanish,
        "fr" => names.french,
        "ja" => names.japanese,
        "pt-BR" => names.brazilian_portuguese,
        "ru" => names.russian,
        "zh-CN" => names.simplified_chinese,
        _ => names.english,
    };

    non_empty(localized.or(names.english))
}

impl Driver for MaxMindDatabase {
    fn name(&self) -> &str {
        "maxmind_database"
    }

    fn locate<'a>(&'a self, ip: IpAddr) -> BoxFuture<'a, Result<Option<Location>>> {
        Box::pin(async move { self.lookup(ip) })
    }
}
