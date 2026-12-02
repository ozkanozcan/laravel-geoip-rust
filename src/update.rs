//! Downloading and refreshing the GeoLite2 database.

use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};

use flate2::read::GzDecoder;

use crate::drivers::{HttpOptions, http_client};
use crate::error::{Error, Result};

/// Official MaxMind database download endpoint. The full URL is
/// `{url}/{edition}/download?suffix=tar.gz`.
pub const DEFAULT_DOWNLOAD_URL: &str = "https://download.maxmind.com/geoip/databases";

/// What an update produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateReport {
    /// Where the database was written.
    pub path: PathBuf,
    /// Size of the written `.mmdb` file in bytes.
    pub bytes: u64,
}

/// Downloads a MaxMind database edition (for example `GeoLite2-City`) and replaces the local file.
///
/// Authentication is HTTP Basic with the account ID and license key, as described in MaxMind's
/// ["Updating databases"](https://dev.maxmind.com/geoip/updating-databases/) guide. The license key
/// is sent only in the `Authorization` header: it never appears in a URL, error or log line, and
/// is redacted from `Debug` output.
#[derive(Clone)]
pub struct DatabaseUpdater {
    client: reqwest::Client,
    url: String,
    edition: String,
    account_id: String,
    license_key: String,
    target: PathBuf,
}

impl fmt::Debug for DatabaseUpdater {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DatabaseUpdater")
            .field("url", &self.url)
            .field("edition", &self.edition)
            .field("account_id", &self.account_id)
            .field("license_key", &"<redacted>")
            .field("target", &self.target)
            .finish_non_exhaustive()
    }
}

impl DatabaseUpdater {
    /// Create an updater.
    ///
    /// # Errors
    ///
    /// [`Error::Config`] when the account ID or license key is empty, or the edition is not a
    /// plain name such as `GeoLite2-City`.
    pub fn new(
        url: impl Into<String>,
        edition: impl Into<String>,
        account_id: impl Into<String>,
        license_key: impl Into<String>,
        target: impl Into<PathBuf>,
        options: &HttpOptions,
    ) -> Result<Self> {
        let edition = edition.into();
        let account_id = account_id.into();
        let license_key = license_key.into();

        if account_id.trim().is_empty() || license_key.trim().is_empty() {
            return Err(Error::Config(
                "updating the database needs MAXMIND_ACCOUNT_ID and MAXMIND_LICENSE_KEY".to_owned(),
            ));
        }

        if edition.is_empty()
            || !edition
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(Error::Config(format!("[{edition}] is not a valid database edition")));
        }

        Ok(Self {
            client: http_client(options)?,
            url: url.into().trim_end_matches('/').to_owned(),
            edition,
            account_id,
            license_key,
            target: target.into(),
        })
    }

    /// Download the edition and atomically replace the target file.
    ///
    /// The archive is unpacked next to the target, opened with the MaxMind reader to make sure it
    /// is a valid database, and only then moved over the old file, so a failed download never
    /// leaves a broken database behind.
    ///
    /// # Errors
    ///
    /// [`Error::Http`] for transport failures, [`Error::Update`] for a rejected download, a bad
    /// archive or file system problems.
    pub async fn update(&self) -> Result<UpdateReport> {
        let response = self
            .client
            .get(format!("{}/{}/download", self.url, self.edition))
            .query(&[("suffix", "tar.gz")])
            .basic_auth(&self.account_id, Some(&self.license_key))
            .send()
            .await?;
        let status = response.status();

        if !status.is_success() {
            let hint = match status.as_u16() {
                401 => " (check MAXMIND_ACCOUNT_ID and MAXMIND_LICENSE_KEY)",
                403 => " (the license key may not include this edition)",
                429 => " (download limit reached, try again tomorrow)",
                _ => "",
            };

            return Err(Error::Update(format!(
                "MaxMind answered HTTP {}{hint}",
                status.as_u16()
            )));
        }

        let archive = response.bytes().await?;

        extract_database(&archive, &self.target)
    }
}

/// Unpack the first `.mmdb` file of a `tar.gz` archive over `target`, after validating it.
///
/// # Errors
///
/// [`Error::Update`] when the archive is damaged, holds no `.mmdb` file, the file is not a valid
/// MaxMind database, or the target cannot be written.
pub fn extract_database(archive: &[u8], target: &Path) -> Result<UpdateReport> {
    let failure = |message: String| Error::Update(message);

    let mut entries = tar::Archive::new(GzDecoder::new(archive));
    let entries = entries
        .entries()
        .map_err(|error| failure(format!("unreadable archive: {error}")))?;

    let mut database = None;

    for entry in entries {
        let mut entry = entry.map_err(|error| failure(format!("unreadable archive: {error}")))?;
        let is_database = entry
            .path()
            .map(|path| path.extension().is_some_and(|extension| extension == "mmdb"))
            .unwrap_or(false);

        if is_database {
            let mut bytes = Vec::new();
            entry
                .read_to_end(&mut bytes)
                .map_err(|error| failure(format!("unreadable archive: {error}")))?;
            database = Some(bytes);

            break;
        }
    }

    let bytes = database.ok_or_else(|| failure("the archive holds no .mmdb file".to_owned()))?;

    if let Some(directory) = target.parent().filter(|directory| !directory.as_os_str().is_empty()) {
        std::fs::create_dir_all(directory)
            .map_err(|error| failure(format!("cannot create [{}]: {error}", directory.display())))?;
    }

    let mut staging = target.as_os_str().to_owned();
    staging.push(".download");
    let staging = PathBuf::from(staging);

    std::fs::write(&staging, &bytes)
        .map_err(|error| failure(format!("cannot write [{}]: {error}", staging.display())))?;

    if let Err(error) = maxminddb::Reader::open_readfile(&staging) {
        let _ = std::fs::remove_file(&staging);

        return Err(failure(format!("the downloaded file is not a valid database: {error}")));
    }

    std::fs::rename(&staging, target).map_err(|error| {
        let _ = std::fs::remove_file(&staging);

        failure(format!("cannot replace [{}]: {error}", target.display()))
    })?;

    Ok(UpdateReport {
        path: target.to_path_buf(),
        bytes: bytes.len() as u64,
    })
}
