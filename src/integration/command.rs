use ::laravel::config::Section;
use ::laravel::console::{Console, command};

use crate::integration::config::GeoipConfig;
use crate::update::DatabaseUpdater;

/// Download or refresh the MaxMind GeoLite2 database.
///
/// Needs MAXMIND_ACCOUNT_ID and MAXMIND_LICENSE_KEY. The license key is never printed or logged.
#[command("geoip:update")]
pub async fn geoip_update(
    /// Edition to download instead of GEOIP_DATABASE_EDITION, for example GeoLite2-Country.
    #[arg(long)]
    edition: Option<String>,
    /// Write to this file instead of GEOIP_DATABASE_PATH.
    #[arg(long)]
    path: Option<String>,
    console: &mut Console,
    config: Section<GeoipConfig>,
) -> u8 {
    let edition = edition
        .filter(|edition| !edition.is_empty())
        .unwrap_or_else(|| config.database_edition.clone());
    let target = path
        .filter(|path| !path.is_empty())
        .map_or_else(|| config.database_path(), std::path::PathBuf::from);

    let updater = match DatabaseUpdater::new(
        config.download_url.clone(),
        edition.clone(),
        config.maxmind_account_id.clone().unwrap_or_default(),
        config.maxmind_license_key.clone().unwrap_or_default(),
        target,
        &config.http_options(),
    ) {
        Ok(updater) => updater,
        Err(error) => {
            console.error(error.to_string());

            return 1;
        }
    };

    console.info(format!("Downloading {edition}..."));

    match updater.update().await {
        Ok(report) => {
            console.success(format!(
                "Database updated: {} ({} bytes).",
                report.path.display(),
                report.bytes
            ));

            0
        }
        Err(error) => {
            console.error(format!("Could not update the database: {error}"));

            1
        }
    }
}
