//! The local MaxMind database driver and the database updater, against the MaxMind-DB fixture.

use std::io::Write;
use std::path::Path;

use flate2::Compression;
use flate2::write::GzEncoder;
use laravel_geoip::{DatabaseUpdater, Driver, GeoIp, HttpOptions, MaxMindDatabase, extract_database};
use wiremock::matchers::{basic_auth, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/GeoIP2-City-Test.mmdb");
const LICENSE_KEY: &str = "super-secret-license-key";

fn archive(file_name: &str, contents: &[u8]) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_gnu();

    header.set_size(contents.len() as u64);
    header.set_mode(0o644);
    header.set_cksum();
    builder
        .append_data(&mut header, file_name, contents)
        .expect("append to the test archive");

    let tar_bytes = builder.into_inner().expect("finish the test archive");
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());

    encoder.write_all(&tar_bytes).expect("compress the test archive");
    encoder.finish().expect("finish compression")
}

fn fixture_archive() -> Vec<u8> {
    let database = std::fs::read(FIXTURE).expect("read the fixture database");

    archive("GeoLite2-City_20261201/GeoLite2-City.mmdb", &database)
}

#[tokio::test]
async fn the_database_driver_reads_city_data() {
    let driver = MaxMindDatabase::new(FIXTURE, "en");
    let location = driver
        .locate("2.125.160.216".parse().expect("address"))
        .await
        .expect("lookup")
        .expect("known address");

    assert_eq!(location.iso_code.as_deref(), Some("GB"));
    assert_eq!(location.country.as_deref(), Some("United Kingdom"));
    assert_eq!(location.city.as_deref(), Some("Boxford"));
    assert_eq!(location.state.as_deref(), Some("ENG"));
    assert_eq!(location.state_name.as_deref(), Some("England"));
    assert_eq!(location.postal_code.as_deref(), Some("OX1"));
    assert_eq!(location.timezone.as_deref(), Some("Europe/London"));
    assert_eq!(location.continent.as_deref(), Some("EU"));
    assert_eq!(location.currency.as_deref(), Some("GBP"));
    assert_eq!(location.lat, Some(51.75));
    assert_eq!(location.lon, Some(-1.25));
    assert_eq!(location.driver.as_deref(), Some("maxmind_database"));
}

#[tokio::test]
async fn the_database_driver_uses_the_requested_locale() {
    let driver = MaxMindDatabase::new(FIXTURE, "ru");
    let location = driver
        .locate("89.160.20.128".parse().expect("address"))
        .await
        .expect("lookup")
        .expect("known address");

    assert_eq!(location.iso_code.as_deref(), Some("SE"));
    assert_ne!(location.country.as_deref(), Some("Sweden"));
}

#[tokio::test]
async fn an_address_missing_from_the_database_is_unknown() {
    let driver = MaxMindDatabase::new(FIXTURE, "en");

    assert!(
        driver
            .locate("8.8.8.8".parse().expect("address"))
            .await
            .expect("lookup")
            .is_none()
    );
}

#[tokio::test]
async fn a_missing_database_file_explains_how_to_get_it() {
    let driver = MaxMindDatabase::new("/nonexistent/GeoLite2-City.mmdb", "en");
    let error = driver
        .locate("8.8.8.8".parse().expect("address"))
        .await
        .expect_err("missing file");

    assert!(error.to_string().contains("geoip:update"));
}

#[tokio::test]
async fn geoip_resolves_a_real_address_through_the_database() {
    let geoip = GeoIp::builder().driver(MaxMindDatabase::new(FIXTURE, "en")).build();
    let location = geoip.locate("2.125.160.216").await.expect("lookup");

    assert!(!location.default);
    assert_eq!(location.to_string(), "Boxford, England, United Kingdom");
}

#[tokio::test]
async fn the_driver_reloads_a_replaced_database_file() {
    let directory = tempfile::tempdir().expect("temp dir");
    let target = directory.path().join("city.mmdb");

    std::fs::copy(FIXTURE, &target).expect("copy the fixture");

    let driver = MaxMindDatabase::new(&target, "en");
    let ip = "2.125.160.216".parse().expect("address");

    assert!(driver.locate(ip).await.expect("lookup").is_some());

    // Replace the file with a garbage one: the changed mtime forces a reload, which now fails.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    std::fs::write(&target, b"not a database").expect("overwrite");

    assert!(driver.locate(ip).await.is_err());
}

#[test]
fn extracting_an_archive_writes_a_valid_database() {
    let directory = tempfile::tempdir().expect("temp dir");
    let target = directory.path().join("nested").join("GeoLite2-City.mmdb");

    let report = extract_database(&fixture_archive(), &target).expect("extract");

    assert_eq!(report.path, target);
    assert_eq!(report.bytes, std::fs::metadata(FIXTURE).expect("fixture").len());
    assert!(maxminddb::Reader::open_readfile(&target).is_ok());
    assert!(!Path::new(&format!("{}.download", target.display())).exists());
}

#[test]
fn an_archive_without_a_database_is_rejected() {
    let directory = tempfile::tempdir().expect("temp dir");
    let target = directory.path().join("city.mmdb");
    let error = extract_database(&archive("README.txt", b"hello"), &target).expect_err("no database");

    assert!(error.to_string().contains("no .mmdb"));
    assert!(!target.exists());
}

#[test]
fn an_invalid_database_never_replaces_the_old_one() {
    let directory = tempfile::tempdir().expect("temp dir");
    let target = directory.path().join("city.mmdb");

    std::fs::copy(FIXTURE, &target).expect("copy");

    let error = extract_database(&archive("city.mmdb", b"garbage"), &target).expect_err("invalid");

    assert!(error.to_string().contains("not a valid database"));
    assert!(maxminddb::Reader::open_readfile(&target).is_ok());
}

fn updater(server: &MockServer, target: &Path) -> DatabaseUpdater {
    DatabaseUpdater::new(
        server.uri(),
        "GeoLite2-City",
        "12345",
        LICENSE_KEY,
        target,
        &HttpOptions::default(),
    )
    .expect("updater")
}

#[tokio::test]
async fn the_updater_downloads_with_basic_auth_and_installs_the_database() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/GeoLite2-City/download"))
        .and(query_param("suffix", "tar.gz"))
        .and(basic_auth("12345", LICENSE_KEY))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(fixture_archive()))
        .expect(1)
        .mount(&server)
        .await;

    let directory = tempfile::tempdir().expect("temp dir");
    let target = directory.path().join("GeoLite2-City.mmdb");
    let report = updater(&server, &target).update().await.expect("update");

    assert_eq!(report.path, target);
    assert!(maxminddb::Reader::open_readfile(&target).is_ok());

    // The key travels in the Authorization header only, never in the URL.
    let requests = server.received_requests().await.unwrap_or_default();

    assert!(!requests[0].url.as_str().contains(LICENSE_KEY));
}

#[tokio::test]
async fn a_rejected_download_reports_the_status_without_the_key() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;

    let directory = tempfile::tempdir().expect("temp dir");
    let target = directory.path().join("GeoLite2-City.mmdb");
    let error = updater(&server, &target).update().await.expect_err("rejected");
    let message = error.to_string();

    assert!(message.contains("401"));
    assert!(!message.contains(LICENSE_KEY));
    assert!(!target.exists());
}

#[test]
fn the_updater_needs_credentials_and_a_plain_edition_name() {
    let options = HttpOptions::default();
    let missing = DatabaseUpdater::new("http://x", "GeoLite2-City", "", "", "/tmp/x.mmdb", &options);
    let traversal = DatabaseUpdater::new("http://x", "../evil", "1", "k", "/tmp/x.mmdb", &options);

    assert!(missing.is_err());
    assert!(traversal.is_err());
}

#[test]
fn the_updater_debug_output_hides_the_license_key() {
    let directory = tempfile::tempdir().expect("temp dir");
    let updater = DatabaseUpdater::new(
        "http://x",
        "GeoLite2-City",
        "1",
        LICENSE_KEY,
        directory.path().join("x.mmdb"),
        &HttpOptions::default(),
    )
    .expect("updater");

    assert!(!format!("{updater:?}").contains(LICENSE_KEY));
}
