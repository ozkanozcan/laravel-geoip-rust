# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project follows
[Semantic Versioning](https://semver.org/) (0.x releases may change the API between minor versions).

## [0.1.5] - 2026-12-25

### Changed

- Accept Laravel Rust 0.5 as well as 0.1 to 0.4 (`laravel-rust = ">=0.1, <0.6"`). No code changes; the package builds
  and its tests pass on 0.5.

## [0.1.4] - 2026-12-18

### Changed

- The `laravel` feature now accepts Laravel Rust 0.4 as well as 0.1 to 0.3 (`laravel-rust = ">=0.1, <0.5"`). No
  code changes; the package builds and its tests pass on 0.4.

## [0.1.3] - 2026-12-09

### Changed

- The `laravel` feature now accepts Laravel Rust 0.3 as well as 0.1 and 0.2 (`laravel-rust = ">=0.1, <0.4"`). No
  code changes; the package builds and its tests pass on 0.3.

## [0.1.2] - 2026-12-05

### Changed

- The `laravel` feature now accepts Laravel Rust 0.2 as well as 0.1 (`laravel-rust = ">=0.1, <0.3"`). No code
  changes; the package builds and its tests pass on both lines.

## [0.1.1] - 2026-12-02

### Changed

- README states that this is a community package, not an official Laravel package, and links to the full list of OzSuite packages.

## [0.1.0] - 2026-12-02

First release. A Rust counterpart of the PHP packages `torann/geoip` and `stevebauman/location`.

### Added

- `GeoIp` lookup service with an ordered driver chain (fallbacks), optional result caching and a configurable
  default location for private, loopback and other reserved addresses.
- Drivers: `MaxMindDatabase` (local GeoLite2 / GeoIP2 `.mmdb` via the `maxminddb` crate, reloaded when the file
  changes), `MaxMindApi` (GeoIP / GeoLite web service), `IpInfo` (ipinfo.io) and `IpApi` (ip-api.com).
- `Location` with country, ISO code, city, region, postal code, latitude, longitude, time zone, continent and
  currency (from the service, or from the country code).
- `DatabaseUpdater` that downloads a GeoLite2 edition with the MaxMind license key, validates it and replaces the
  local file atomically.
- `laravel` feature (default): `GeoipConfig` section (`GEOIP_*`, `MAXMIND_*`, `IPINFO_*`, `IPAPI_*` variables),
  `GeoipServiceProvider` (singleton in the container, framework cache adapter), the `ClientLocation` request
  extractor, `request.geoip()` and the `geoip:update` command.
