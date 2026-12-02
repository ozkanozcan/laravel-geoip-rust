//! Web service drivers, the fallback chain, caching and the default location, against wiremock.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use laravel_geoip::{
    BoxFuture, DefaultLocation, Driver, Error, GeoIp, HttpOptions, IpApi, IpInfo, Location, MaxMindApi, MemoryCache,
};
use serde_json::json;
use wiremock::matchers::{basic_auth, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const SECRET: &str = "very-secret-token";

fn options() -> HttpOptions {
    HttpOptions::default()
}

#[tokio::test]
async fn ipinfo_maps_the_documented_response() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/8.8.8.8/json"))
        .and(header("authorization", format!("Bearer {SECRET}").as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "ip": "8.8.8.8", "hostname": "dns.google", "city": "Mountain View", "region": "California",
            "country": "US", "loc": "37.4056,-122.0775", "postal": "94043", "timezone": "America/Los_Angeles"
        })))
        .expect(1)
        .mount(&server)
        .await;

    let driver = IpInfo::new(server.uri(), Some(SECRET.to_owned()), &options()).expect("driver");
    let location = driver
        .locate("8.8.8.8".parse().expect("address"))
        .await
        .expect("lookup")
        .expect("known");

    assert_eq!(location.iso_code.as_deref(), Some("US"));
    assert_eq!(location.city.as_deref(), Some("Mountain View"));
    assert_eq!(location.state_name.as_deref(), Some("California"));
    assert_eq!(location.lat, Some(37.4056));
    assert_eq!(location.lon, Some(-122.0775));
    assert_eq!(location.postal_code.as_deref(), Some("94043"));
    assert_eq!(location.timezone.as_deref(), Some("America/Los_Angeles"));
    assert_eq!(location.currency.as_deref(), Some("USD"));
    assert!(!format!("{driver:?}").contains(SECRET));
}

#[tokio::test]
async fn ipinfo_bogon_and_errors() {
    let server = MockServer::start().await;

    Mock::given(path("/10.0.0.1/json"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "ip": "10.0.0.1", "bogon": true })))
        .mount(&server)
        .await;
    Mock::given(path("/1.1.1.1/json"))
        .respond_with(ResponseTemplate::new(429))
        .mount(&server)
        .await;

    let driver = IpInfo::new(server.uri(), None, &options()).expect("driver");

    assert!(
        driver
            .locate("10.0.0.1".parse().expect("address"))
            .await
            .expect("bogon")
            .is_none()
    );

    let error = driver
        .locate("1.1.1.1".parse().expect("address"))
        .await
        .expect_err("rate limited");

    assert!(error.to_string().contains("429"));
}

#[tokio::test]
async fn ip_api_maps_the_documented_response() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/8.8.8.8"))
        .and(query_param(
            "fields",
            "status,message,country,countryCode,region,regionName,city,zip,lat,lon,timezone,currency,query",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success", "country": "United States", "countryCode": "US", "region": "VA",
            "regionName": "Virginia", "city": "Ashburn", "zip": "20149", "lat": 39.03, "lon": -77.5,
            "timezone": "America/New_York", "currency": "USD", "query": "8.8.8.8"
        })))
        .expect(1)
        .mount(&server)
        .await;

    let driver = IpApi::new(server.uri(), None, &options()).expect("driver");
    let location = driver
        .locate("8.8.8.8".parse().expect("address"))
        .await
        .expect("lookup")
        .expect("known");

    assert_eq!(location.country.as_deref(), Some("United States"));
    assert_eq!(location.state.as_deref(), Some("VA"));
    assert_eq!(location.state_name.as_deref(), Some("Virginia"));
    assert_eq!(location.city.as_deref(), Some("Ashburn"));
    assert_eq!(location.lat, Some(39.03));
    assert_eq!(location.currency.as_deref(), Some("USD"));
    assert_eq!(location.driver.as_deref(), Some("ip_api"));
}

#[tokio::test]
async fn ip_api_failure_status_is_an_error_with_the_message() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "status": "fail", "message": "reserved range" })),
        )
        .mount(&server)
        .await;

    let driver = IpApi::new(server.uri(), Some(SECRET.to_owned()), &options()).expect("driver");
    let error = driver
        .locate("8.8.4.4".parse().expect("address"))
        .await
        .expect_err("fail");

    assert!(error.to_string().contains("reserved range"));
    assert!(!error.to_string().contains(SECRET));
    assert!(!format!("{driver:?}").contains(SECRET));
}

#[tokio::test]
async fn maxmind_api_uses_basic_auth_and_maps_the_city_response() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/81.2.69.142"))
        .and(basic_auth("12345", SECRET))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "city": { "names": { "en": "London", "de": "London" } },
            "continent": { "code": "EU" },
            "country": { "iso_code": "GB", "names": { "en": "United Kingdom", "de": "Vereinigtes Koenigreich" } },
            "location": { "latitude": 51.5142, "longitude": -0.0931, "time_zone": "Europe/London" },
            "postal": { "code": "EC1" },
            "subdivisions": [{ "iso_code": "ENG", "names": { "en": "England" } }],
            "traits": { "ip_address": "81.2.69.142" }
        })))
        .expect(2)
        .mount(&server)
        .await;

    let english = MaxMindApi::new(server.uri(), "12345", SECRET, "en", &options()).expect("driver");
    let german = MaxMindApi::new(server.uri(), "12345", SECRET, "de", &options()).expect("driver");
    let ip = "81.2.69.142".parse().expect("address");
    let location = english.locate(ip).await.expect("lookup").expect("known");

    assert_eq!(location.iso_code.as_deref(), Some("GB"));
    assert_eq!(location.city.as_deref(), Some("London"));
    assert_eq!(location.state.as_deref(), Some("ENG"));
    assert_eq!(location.postal_code.as_deref(), Some("EC1"));
    assert_eq!(location.continent.as_deref(), Some("EU"));
    assert_eq!(location.timezone.as_deref(), Some("Europe/London"));
    assert_eq!(location.currency.as_deref(), Some("GBP"));
    assert_eq!(
        german
            .locate(ip)
            .await
            .expect("lookup")
            .expect("known")
            .country
            .as_deref(),
        Some("Vereinigtes Koenigreich")
    );
    assert!(!format!("{english:?}").contains(SECRET));
}

#[tokio::test]
async fn maxmind_api_error_bodies_are_reported_and_404_is_unknown() {
    let server = MockServer::start().await;

    Mock::given(path("/1.1.1.1"))
        .respond_with(
            ResponseTemplate::new(401)
                .set_body_json(json!({ "code": "AUTHORIZATION_INVALID", "error": "Invalid auth credentials" })),
        )
        .mount(&server)
        .await;
    Mock::given(path("/2.2.2.2"))
        .respond_with(
            ResponseTemplate::new(404).set_body_json(
                json!({ "code": "IP_ADDRESS_NOT_FOUND", "error": "The address is not in the database" }),
            ),
        )
        .mount(&server)
        .await;

    let driver = MaxMindApi::new(server.uri(), "1", SECRET, "en", &options()).expect("driver");
    let error = driver
        .locate("1.1.1.1".parse().expect("address"))
        .await
        .expect_err("unauthorized");

    assert!(error.to_string().contains("AUTHORIZATION_INVALID"));
    assert!(!error.to_string().contains(SECRET));
    assert!(
        driver
            .locate("2.2.2.2".parse().expect("address"))
            .await
            .expect("lookup")
            .is_none()
    );
}

#[test]
fn maxmind_api_requires_credentials() {
    assert!(matches!(
        MaxMindApi::new("http://x", "", "", "en", &options()),
        Err(Error::Config(_))
    ));
}

struct Counting {
    name: &'static str,
    calls: Arc<AtomicUsize>,
    answer: Option<&'static str>,
}

impl Driver for Counting {
    fn name(&self) -> &str {
        self.name
    }

    fn locate<'a>(&'a self, ip: std::net::IpAddr) -> BoxFuture<'a, laravel_geoip::Result<Option<Location>>> {
        Box::pin(async move {
            self.calls.fetch_add(1, Ordering::SeqCst);

            match self.answer {
                Some("error") => Err(Error::Database("boom".to_owned())),
                Some(country) => {
                    let mut location = Location::new(ip.to_string());
                    location.country = Some(country.to_owned());
                    location.driver = Some(self.name.to_owned());

                    Ok(Some(location))
                }
                None => Ok(None),
            }
        })
    }
}

fn counting(name: &'static str, answer: Option<&'static str>) -> (Counting, Arc<AtomicUsize>) {
    let calls = Arc::new(AtomicUsize::new(0));

    (
        Counting {
            name,
            calls: Arc::clone(&calls),
            answer,
        },
        calls,
    )
}

#[tokio::test]
async fn the_chain_falls_back_after_errors_and_unknown_answers() {
    let (broken, broken_calls) = counting("broken", Some("error"));
    let (unknown, unknown_calls) = counting("unknown", None);
    let (working, working_calls) = counting("working", Some("Norway"));
    let (never, never_calls) = counting("never", Some("Sweden"));

    let geoip = GeoIp::builder()
        .driver(broken)
        .driver(unknown)
        .driver(working)
        .driver(never)
        .build();
    let location = geoip.locate("8.8.8.8").await.expect("lookup");

    assert_eq!(location.country.as_deref(), Some("Norway"));
    assert_eq!(location.driver.as_deref(), Some("working"));
    assert_eq!(broken_calls.load(Ordering::SeqCst), 1);
    assert_eq!(unknown_calls.load(Ordering::SeqCst), 1);
    assert_eq!(working_calls.load(Ordering::SeqCst), 1);
    assert_eq!(never_calls.load(Ordering::SeqCst), 0);
    assert_eq!(geoip.driver_names(), ["broken", "unknown", "working", "never"]);
}

#[tokio::test]
async fn a_failed_chain_returns_the_last_error_or_the_default_location() {
    let (broken, _) = counting("broken", Some("error"));
    let (unknown, _) = counting("unknown", None);
    let failing = GeoIp::builder().driver(unknown).driver(broken).build();

    assert!(matches!(failing.locate("8.8.8.8").await, Err(Error::Database(_))));

    let (unknown, _) = counting("unknown", None);
    let silent = GeoIp::builder().driver(unknown).build();

    assert!(matches!(silent.locate("8.8.8.8").await, Err(Error::NotFound(_))));

    let location = silent.locate_or_default("8.8.8.8").await;

    assert!(location.default);
    assert_eq!(location.ip, "8.8.8.8");
    assert_eq!(location.city.as_deref(), Some("New Haven"));
}

#[tokio::test]
async fn private_and_local_addresses_get_the_default_location_without_a_lookup() {
    let (driver, calls) = counting("never", Some("Sweden"));
    let custom = DefaultLocation {
        city: "Ankara".to_owned(),
        iso_code: "TR".to_owned(),
        ..DefaultLocation::default()
    };
    let geoip = GeoIp::builder().driver(driver).default_location(custom).build();

    for ip in ["127.0.0.1", "192.168.1.20", "10.0.0.8", "::1", "fe80::1"] {
        let location = geoip.locate(ip).await.expect("default location");

        assert!(location.default, "{ip}");
        assert_eq!(location.city.as_deref(), Some("Ankara"));
        assert_eq!(location.driver, None);
    }

    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn invalid_addresses_are_rejected_or_defaulted() {
    let geoip = GeoIp::builder().build();

    assert!(matches!(geoip.locate("not-an-ip").await, Err(Error::InvalidIp(_))));
    assert!(geoip.locate_or_default("not-an-ip").await.default);
}

#[tokio::test]
async fn lookups_are_cached_and_defaults_are_not() {
    let (driver, calls) = counting("counted", Some("Norway"));
    let geoip = GeoIp::builder().driver(driver).cache(MemoryCache::new()).build();

    let first = geoip.locate("8.8.8.8").await.expect("first");
    let second = geoip.locate("8.8.8.8").await.expect("second");
    let other = geoip.locate("1.1.1.1").await.expect("other");

    assert_eq!(first, second);
    assert_eq!(other.ip, "1.1.1.1");
    assert_eq!(calls.load(Ordering::SeqCst), 2);

    geoip.locate("127.0.0.1").await.expect("default");
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_web_service_is_called_once_for_repeated_lookups() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "city": "Oslo", "country": "NO" })))
        .expect(1)
        .mount(&server)
        .await;

    let geoip = GeoIp::builder()
        .driver(IpInfo::new(server.uri(), None, &options()).expect("driver"))
        .cache(MemoryCache::new())
        .build();

    for _ in 0..3 {
        assert_eq!(
            geoip.locate("5.5.5.5").await.expect("lookup").city.as_deref(),
            Some("Oslo")
        );
    }
}

#[tokio::test]
async fn a_failing_web_service_falls_through_to_the_next_driver() {
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/8.8.8.8/json"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/8.8.8.8"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success", "country": "United States", "countryCode": "US", "city": "Ashburn",
            "lat": 39.0, "lon": -77.5, "timezone": "America/New_York", "query": "8.8.8.8"
        })))
        .mount(&server)
        .await;

    let geoip = GeoIp::builder()
        .driver(IpInfo::new(server.uri(), None, &options()).expect("driver"))
        .driver(IpApi::new(server.uri(), None, &options()).expect("driver"))
        .build();
    let location = geoip.locate("8.8.8.8").await.expect("lookup");

    assert_eq!(location.driver.as_deref(), Some("ip_api"));
}

#[test]
fn a_location_serializes_to_json() {
    let mut location = Location::new("1.2.3.4");
    location.city = Some("Oslo".to_owned());

    assert_eq!(location.to_json()["city"], "Oslo");
    assert_eq!(location.to_json()["default"], false);
}
