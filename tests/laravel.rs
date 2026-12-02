//! The Laravel Rust integration: provider, config section, container, request helpers and `geoip:update`.
#![cfg(feature = "laravel")]

use std::io::Write;

use flate2::Compression;
use flate2::write::GzEncoder;
use laravel::foundation::ApplicationBuilder;
use laravel::http::Request;
use laravel::testing::prelude::*;
use laravel_geoip::{ClientLocation, GeoIp, GeoipConfig, GeoipRequest, GeoipServiceProvider};
use serde_json::json;
use wiremock::matchers::{basic_auth, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/GeoIP2-City-Test.mmdb");
const LICENSE_KEY: &str = "super-secret-license-key";

async fn where_am_i(location: ClientLocation) -> String {
    format!(
        "{}|{}|{}",
        location.city.as_deref().unwrap_or("?"),
        location.iso_code.as_deref().unwrap_or("?"),
        location.default
    )
}

async fn where_with_request(request: Request) -> laravel::Result<String> {
    let location = request.geoip().await?;

    Ok(location.country.unwrap_or_default())
}

fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(GeoipServiceProvider);
        })
        .with_env("GEOIP_DATABASE_PATH", FIXTURE)
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/where", where_am_i);
                route.get("/country", where_with_request);
            });
        })
        .with_middleware(|middleware, _| {
            middleware.trust_proxies(["*"]);
        })
}

fn create() -> Application {
    configure().create()
}

#[laravel::test(app = create)]
async fn the_service_is_resolved_from_the_container(app: Application) -> laravel::Result<()> {
    let geoip = app.resolve::<GeoIp>().await;

    assert_eq!(geoip.driver_names(), ["maxmind_database"]);

    let location = geoip.locate("2.125.160.216").await?;

    assert_eq!(location.city.as_deref(), Some("Boxford"));

    Ok(())
}

#[laravel::test]
async fn the_config_section_has_the_documented_defaults() {
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(GeoipServiceProvider);
        })
        .create();
    let settings = app.config().section::<GeoipConfig>().clone();

    assert_eq!(settings.driver, "maxmind_database");
    assert!(settings.fallback.is_empty());
    assert_eq!(settings.database_path, "storage/app/geoip/GeoLite2-City.mmdb");
    assert_eq!(settings.database_edition, "GeoLite2-City");
    assert_eq!(settings.download_url, "https://download.maxmind.com/geoip/databases");
    assert_eq!(settings.maxmind_api_url, "https://geolite.info/geoip/v2.1/city");
    assert_eq!(settings.ipinfo_url, "https://ipinfo.io");
    assert_eq!(settings.ip_api_url, "http://ip-api.com/json");
    assert_eq!(settings.locale, "en");
    assert!(settings.cache);
    assert_eq!(std::time::Duration::from(settings.cache_ttl).as_secs(), 86_400);
    assert_eq!(settings.default_city, "New Haven");
    assert_eq!(settings.default_location().iso_code, "US");
    assert!(settings.maxmind_license_key.is_none());
}

#[laravel::test]
async fn the_config_section_reads_the_environment_and_hides_secrets() {
    let app = configure()
        .with_envs([
            ("GEOIP_DRIVER", "ipinfo"),
            ("GEOIP_FALLBACK", "ip_api, maxmind_database , ipinfo"),
            ("MAXMIND_ACCOUNT_ID", "42"),
            ("MAXMIND_LICENSE_KEY", LICENSE_KEY),
            ("IPINFO_TOKEN", "token-123456"),
            ("GEOIP_CACHE", "false"),
            ("GEOIP_CACHE_TTL", "60"),
            ("GEOIP_DEFAULT_CITY", "Ankara"),
            ("GEOIP_DEFAULT_LAT", "39.93"),
        ])
        .create();
    let settings = app.config().section::<GeoipConfig>().clone();

    assert_eq!(settings.driver_chain(), ["ipinfo", "ip_api", "maxmind_database"]);
    assert_eq!(settings.maxmind_account_id.as_deref(), Some("42"));
    assert!(!settings.cache);
    assert_eq!(std::time::Duration::from(settings.cache_ttl).as_secs(), 60);
    assert_eq!(settings.default_location().city, "Ankara");
    assert_eq!(settings.default_location().lat, 39.93);

    let debug = format!("{settings:?}");

    assert!(!debug.contains(LICENSE_KEY));
    assert!(!debug.contains("token-123456"));
}

#[laravel::test]
async fn an_unknown_driver_name_fails_when_the_service_is_resolved() {
    let app = configure().with_env("GEOIP_DRIVER", "carrier_pigeon").create();
    let result = app.scope(async || laravel::resolve::<GeoIp>().await.map(|_| ())).await;

    assert!(result.is_err_and(|error| error.to_string().contains("carrier_pigeon")));
}

#[laravel::test]
async fn the_web_service_driver_without_credentials_fails_clearly() {
    let app = configure().with_env("GEOIP_DRIVER", "maxmind_api").create();
    let result = app.scope(async || laravel::resolve::<GeoIp>().await.map(|_| ())).await;

    assert!(result.is_err_and(|error| error.to_string().contains("MAXMIND_LICENSE_KEY")));
}

#[laravel::test]
async fn the_extractor_locates_the_forwarded_client_address() {
    let app = create();

    app.get("/where")
        .header("x-forwarded-for", "2.125.160.216")
        .await
        .assert_ok()
        .assert_see("Boxford|GB|false");
}

#[laravel::test]
async fn a_local_client_gets_the_default_location() {
    let app = create();

    app.get("/where").await.assert_ok().assert_see("New Haven|US|true");
}

#[laravel::test]
async fn the_request_helper_follows_the_same_address_detection() {
    let app = create();

    app.get("/country")
        .header("x-forwarded-for", "89.160.20.128")
        .await
        .assert_ok()
        .assert_see("Sweden");
}

#[laravel::test]
async fn forwarded_headers_are_ignored_without_a_trusted_proxy() {
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(GeoipServiceProvider);
        })
        .with_env("GEOIP_DATABASE_PATH", FIXTURE)
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/where", where_am_i);
            });
        })
        .create();

    app.get("/where")
        .header("x-forwarded-for", "2.125.160.216")
        .await
        .assert_ok()
        .assert_see("New Haven|US|true");
}

#[laravel::test]
async fn web_service_results_go_through_the_framework_cache() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/81.2.69.142/json"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "ip": "81.2.69.142", "city": "London", "country": "GB", "loc": "51.5,-0.1", "timezone": "Europe/London"
        })))
        .expect(1)
        .mount(&server)
        .await;

    let app = configure()
        .with_env("GEOIP_DRIVER", "ipinfo")
        .with_env("IPINFO_URL", server.uri())
        .create();

    for _ in 0..2 {
        app.get("/where")
            .header("x-forwarded-for", "81.2.69.142")
            .await
            .assert_ok()
            .assert_see("London|GB|false");
    }
}

#[laravel::test]
async fn caching_can_be_turned_off() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "city": "London", "country": "GB" })))
        .expect(2)
        .mount(&server)
        .await;

    let app = configure()
        .with_env("GEOIP_DRIVER", "ipinfo")
        .with_env("IPINFO_URL", server.uri())
        .with_env("GEOIP_CACHE", "false")
        .create();

    for _ in 0..2 {
        app.get("/where")
            .header("x-forwarded-for", "81.2.69.142")
            .await
            .assert_ok();
    }
}

#[laravel::test]
async fn the_fallback_driver_answers_when_the_primary_fails() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/2.125.160.216/json"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;

    let app = configure()
        .with_env("GEOIP_DRIVER", "ipinfo")
        .with_env("GEOIP_FALLBACK", "maxmind_database")
        .with_env("IPINFO_URL", server.uri())
        .create();

    app.get("/where")
        .header("x-forwarded-for", "2.125.160.216")
        .await
        .assert_ok()
        .assert_see("Boxford|GB|false");
}

fn fixture_archive() -> Vec<u8> {
    let database = std::fs::read(FIXTURE).expect("read the fixture");
    let mut builder = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_gnu();

    header.set_size(database.len() as u64);
    header.set_mode(0o644);
    header.set_cksum();
    builder
        .append_data(
            &mut header,
            "GeoLite2-City_20261201/GeoLite2-City.mmdb",
            database.as_slice(),
        )
        .expect("append");

    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());

    encoder.write_all(&builder.into_inner().expect("tar")).expect("gzip");
    encoder.finish().expect("finish")
}

#[laravel::test]
async fn the_update_command_downloads_and_installs_the_database() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/GeoLite2-City/download"))
        .and(basic_auth("42", LICENSE_KEY))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(fixture_archive()))
        .expect(1)
        .mount(&server)
        .await;

    let directory = tempfile::tempdir().expect("temp dir");
    let target = directory.path().join("geoip").join("city.mmdb");
    let app = configure()
        .with_env("MAXMIND_DOWNLOAD_URL", server.uri())
        .with_env("MAXMIND_ACCOUNT_ID", "42")
        .with_env("MAXMIND_LICENSE_KEY", LICENSE_KEY)
        .with_env("GEOIP_DATABASE_PATH", target.display().to_string())
        .create();

    let result = app.command("geoip:update").await;

    result
        .assert_successful()
        .assert_error_output_contains("Database updated");

    assert!(!result.output().contains(LICENSE_KEY));
    assert!(!result.error_output().contains(LICENSE_KEY));

    assert!(maxminddb::Reader::open_readfile(&target).is_ok());
}

#[laravel::test]
async fn the_update_command_without_a_license_key_fails_without_downloading() {
    let server = MockServer::start().await;
    let app = configure().with_env("MAXMIND_DOWNLOAD_URL", server.uri()).create();

    app.command("geoip:update")
        .await
        .assert_failed()
        .assert_error_output_contains("MAXMIND_LICENSE_KEY");

    assert!(server.received_requests().await.unwrap_or_default().is_empty());
}

#[laravel::test]
async fn the_update_command_reports_a_rejected_download_without_the_key() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;

    let directory = tempfile::tempdir().expect("temp dir");
    let app = configure()
        .with_env("MAXMIND_DOWNLOAD_URL", server.uri())
        .with_env("MAXMIND_ACCOUNT_ID", "42")
        .with_env("MAXMIND_LICENSE_KEY", LICENSE_KEY)
        .with_env(
            "GEOIP_DATABASE_PATH",
            directory.path().join("city.mmdb").display().to_string(),
        )
        .create();

    let result = app.command("geoip:update").await;

    result.assert_failed().assert_error_output_contains("401");

    assert!(!result.output().contains(LICENSE_KEY));
    assert!(!result.error_output().contains(LICENSE_KEY));
}
