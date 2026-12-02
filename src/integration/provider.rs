use std::sync::Arc;

use ::laravel::config::{Config, Env};
use ::laravel::container::Registrar;
use ::laravel::foundation::ServiceProvider;

use crate::cache::LocationCache;
use crate::drivers::{Driver, IpApi, IpInfo, MaxMindApi, MaxMindDatabase};
use crate::error::{Error, Result};
use crate::geoip::{CacheOptions, GeoIp};
use crate::integration::cache::FrameworkCache;
use crate::integration::config::GeoipConfig;

/// Registers the `geoip` config section, the [`GeoIp`] singleton and `geoip:update`.
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(laravel_geoip::GeoipServiceProvider);
/// })
/// ```
///
/// Resolve the service anywhere with `laravel::resolve::<GeoIp>().await?` or `Inject<GeoIp>`.
#[derive(Debug, Clone, Copy, Default)]
pub struct GeoipServiceProvider;

impl ServiceProvider for GeoipServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(async |app| {
            let settings = app.config().section::<GeoipConfig>();

            Ok(build(settings)?)
        });

        app.discover(env!("CARGO_CRATE_NAME"));
    }
}

fn build(settings: &GeoipConfig) -> Result<GeoIp> {
    let options = settings.http_options();
    let mut builder = GeoIp::builder().default_location(settings.default_location());

    let chain = settings.driver_chain();

    if chain.is_empty() {
        return Err(Error::Config("GEOIP_DRIVER is empty".to_owned()));
    }

    for name in chain {
        let driver: Arc<dyn Driver> = match name.as_str() {
            "maxmind_database" | "maxmind" => {
                Arc::new(MaxMindDatabase::new(settings.database_path(), settings.locale.clone()))
            }
            "maxmind_api" => Arc::new(MaxMindApi::new(
                settings.maxmind_api_url.clone(),
                settings.maxmind_account_id.clone().unwrap_or_default(),
                settings.maxmind_license_key.clone().unwrap_or_default(),
                settings.locale.clone(),
                &options,
            )?),
            "ipinfo" => Arc::new(IpInfo::new(
                settings.ipinfo_url.clone(),
                settings.ipinfo_token.clone(),
                &options,
            )?),
            "ip_api" | "ipapi" => Arc::new(IpApi::new(
                settings.ip_api_url.clone(),
                settings.ip_api_key.clone(),
                &options,
            )?),
            other => {
                return Err(Error::Config(format!(
                    "unknown GeoIP driver [{other}]; use maxmind_database, maxmind_api, ipinfo or ip_api"
                )));
            }
        };

        builder = builder.shared_driver(driver);
    }

    if settings.cache {
        let cache: Arc<dyn LocationCache> = Arc::new(FrameworkCache);

        builder = builder.cache_with(
            cache,
            CacheOptions {
                ttl: settings.cache_ttl.into(),
            },
        );
    }

    Ok(builder.build())
}
