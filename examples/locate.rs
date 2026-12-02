//! Locates the client of a request with the framework integration, using a local GeoLite2 database.
//!
//! ```shell
//! GEOIP_DATABASE_PATH=tests/data/GeoIP2-City-Test.mmdb cargo run --example locate
//! ```
//!
//! In a real application the provider is registered in `src/app.rs` and handlers take a
//! `ClientLocation` argument or call `request.geoip()`; this example boots a minimal application
//! and looks one address up through the container.

use laravel::Application;
use laravel_geoip::{GeoIp, GeoipServiceProvider};

#[tokio::main]
async fn main() -> laravel::Result<()> {
    let app = Application::configure()
        .with_providers(|providers| {
            providers.add(GeoipServiceProvider);
        })
        .create();

    let location = app
        .scope(async || {
            let geoip = laravel::resolve::<GeoIp>().await?;

            Ok::<_, laravel::Error>(geoip.locate_or_default("2.125.160.216").await)
        })
        .await?;

    println!("{location} ({:?}, {:?})", location.lat, location.lon);

    Ok(())
}
