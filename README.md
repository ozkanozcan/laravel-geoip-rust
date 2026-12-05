# laravel-geoip

> Part of **OzSuite**, open-source packages for Laravel Rust by Özkan Özcan. A community package, not an official Laravel package. See [all OzSuite packages](https://github.com/ozkanozcan/laravel-rust-packages).

IP geolocation for [Laravel Rust](https://laravel.com/rust): country, city, coordinates, time zone and currency for
an IP address, from a local MaxMind GeoLite2 database or from MaxMind's web service, ipinfo.io and ip-api.com, with
fallbacks, caching and a default location for local addresses. It is the counterpart of the PHP packages
[`torann/geoip`](https://github.com/Torann/laravel-geoip) and
[`stevebauman/location`](https://github.com/stevebauman/location), and the core works without the framework.

> **Beta notice.** Laravel Rust (`laravel-rust` 0.1.x and 0.2.x) is in beta and its API may change before 1.0. All framework
> code in this crate lives in the `integration` module behind the `laravel` feature, so a framework change only
> touches that layer. The lookup core does not depend on the framework.

## Installation

```shell
cargo add laravel-geoip
```

Use only the lookup core, without Laravel Rust:

```shell
cargo add laravel-geoip --no-default-features
```

## Register the provider

Laravel Rust has no package auto-discovery. Add the provider in `src/app.rs`:

```rust
use laravel::Application;
use laravel_geoip::GeoipServiceProvider;

Application::configure().with_providers(|providers| {
    providers.add(GeoipServiceProvider);
})
```

The provider registers the `geoip` config section, a `GeoIp` singleton in the container and the `geoip:update`
command.

## Configuration

Settings are read from the environment. Put them in `.env`:

| Variable | Default | Meaning |
| --- | --- | --- |
| `GEOIP_DRIVER` | `maxmind_database` | Primary driver: `maxmind_database`, `maxmind_api`, `ipinfo` or `ip_api`. |
| `GEOIP_FALLBACK` | none | Comma separated drivers tried when the primary fails or does not know the address. |
| `GEOIP_DATABASE_PATH` | `storage/app/geoip/GeoLite2-City.mmdb` | The `.mmdb` file. |
| `GEOIP_DATABASE_EDITION` | `GeoLite2-City` | Edition downloaded by `geoip:update`. |
| `MAXMIND_ACCOUNT_ID` | none | MaxMind account ID (web service and download). |
| `MAXMIND_LICENSE_KEY` | none | MaxMind license key (web service and download). |
| `MAXMIND_API_URL` | `https://geolite.info/geoip/v2.1/city` | Use `https://geoip.maxmind.com/geoip/v2.1/city` for the paid service. |
| `MAXMIND_DOWNLOAD_URL` | `https://download.maxmind.com/geoip/databases` | Database download base URL. |
| `IPINFO_TOKEN` | none | ipinfo.io token. |
| `IPINFO_URL` | `https://ipinfo.io` | ipinfo.io base URL. |
| `IPAPI_KEY` | none | ip-api.com key (paid plans). |
| `IPAPI_URL` | `http://ip-api.com/json` | ip-api.com endpoint. The free plan is HTTP only and not for commercial use. |
| `GEOIP_LOCALE` | `en` | Place names: `en`, `de`, `es`, `fr`, `ja`, `pt-BR`, `ru`, `zh-CN`. |
| `GEOIP_CACHE` | `true` | Cache lookups in the framework cache (default store). |
| `GEOIP_CACHE_TTL` | `86400` | Cache lifetime in seconds. |
| `GEOIP_TIMEOUT` / `GEOIP_CONNECT_TIMEOUT` | `5` / `3` | Web service timeouts in seconds. |
| `GEOIP_DEFAULT_*` | New Haven, CT, US | `ISO_CODE`, `COUNTRY`, `CITY`, `STATE`, `STATE_NAME`, `POSTAL_CODE`, `LAT`, `LON`, `TIMEZONE`, `CONTINENT`, `CURRENCY` of the default location. |

Secrets are redacted from `Debug` output, never logged and never put in URLs or error messages (MaxMind uses HTTP
Basic authentication, ipinfo.io a bearer token).

## Updating the GeoLite2 database

Create a free MaxMind account, generate a license key and set `MAXMIND_ACCOUNT_ID` and `MAXMIND_LICENSE_KEY`:

```shell
cargo run -- geoip:update
cargo run -- geoip:update --edition=GeoLite2-Country --path=storage/app/geoip/country.mmdb
```

The command downloads `https://download.maxmind.com/geoip/databases/<edition>/download?suffix=tar.gz`, validates the
database and replaces the file atomically. A running application notices the new file and reloads it. Schedule the
command weekly with the framework scheduler; the GeoLite2 databases update on Tuesdays and Fridays.

## Using it in Laravel Rust

```rust
use laravel_geoip::ClientLocation;

// As a handler argument:
async fn welcome(location: ClientLocation) -> String {
    format!("Hello from {}", location.country.as_deref().unwrap_or("somewhere"))
}
```

```rust
use laravel::http::Request;
use laravel_geoip::GeoipRequest;

// In a handler that already takes a Request:
async fn timezone(request: Request) -> laravel::Result<String> {
    Ok(request.geoip().await?.timezone.unwrap_or_default())
}
```

```rust
// Anywhere inside the application:
let geoip = laravel::resolve::<laravel_geoip::GeoIp>().await?;
let location = geoip.locate("81.2.69.142").await?;
```

The client address is `request.ip()`, so it follows the framework's trusted proxy handling: `X-Forwarded-For` is
used only for proxies listed in `middleware.trust_proxies(..)`. Private and local clients resolve to the default
location, as do failed lookups in `ClientLocation` and `request.geoip()` (`location.default` is `true`). Use
`geoip.locate(..)` when you want errors. `ClientLocation` reads the whole request like `Request` does, so use it as
the only body-reading argument. A complete example is in [`examples/locate.rs`](examples/locate.rs).

## Using the core without the framework

```rust
use laravel_geoip::{GeoIp, IpInfo, MaxMindDatabase, MemoryCache, HttpOptions, endpoints};

let geoip = GeoIp::builder()
    .driver(MaxMindDatabase::new("GeoLite2-City.mmdb", "en"))
    .driver(IpInfo::new(endpoints::IPINFO, Some("token".into()), &HttpOptions::default())?)
    .cache(MemoryCache::new())
    .build();

let location = geoip.locate("8.8.8.8").await?;
println!("{} {:?} {:?}", location.city.unwrap_or_default(), location.lat, location.currency);
```

`Location` has `ip`, `iso_code`, `country`, `city`, `state`, `state_name`, `postal_code`, `lat`, `lon`, `timezone`,
`continent`, `currency`, `default` and `driver`. Implement `Driver` for another source, or `LocationCache` for another
cache (the Laravel layer plugs in the framework cache this way).

## Feature flags

| Feature | Default | Effect |
| --- | --- | --- |
| `laravel` | yes | The `integration` module: config, provider, extractor, `geoip:update`. |

## Testing

```shell
cargo test
cargo test --no-default-features
```

Tests use wiremock for the web services and a small MaxMind test database,
`tests/data/GeoIP2-City-Test.mmdb`, from [MaxMind-DB](https://github.com/maxmind/MaxMind-DB) (Apache-2.0 or MIT,
see `tests/data/README.md`). They never contact a real service.

## OzSuite packages

OzSuite is a family of open-source packages for Laravel Rust, maintained by Özkan Özcan. The full, up-to-date list lives at [ozkanozcan/laravel-rust-packages](https://github.com/ozkanozcan/laravel-rust-packages).

## Support and custom work

This package is built and maintained by [Özkan Özcan](https://ozkanozcan.com). See it running in the
[live demo](https://rustdemo.ozkanozcan.com).

Need a fix sooner, a custom feature, a port of another Laravel package, or a project moved to Laravel Rust?
[Hire me](https://ozkanozcan.com/laravel-rust/?utm_source=github&utm_medium=readme&utm_campaign=laravel-geoip-rust): I reply within one working day.

## License

MIT. See [LICENSE](LICENSE).
