//! The native preview's updates: finds the newest `native-v` release on GitHub, downloads its installer, and checks it
//! against the published SHA-256 before the window offers to install it.

use dawsha_accounts::{HttpMethod, HttpRequest, HttpSend};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// The GitHub API address that lists the repository's releases.
pub const RELEASES_URL: &str = "https://api.github.com/repos/mfathy234/dawsha/releases";
/// Only releases whose tag starts with this belong to the native preview.
pub const TAG_PREFIX: &str = "native-v";
/// The User-Agent GitHub expects from API clients.
pub const USER_AGENT: &str = "dawsha-native";
/// The folder inside the native data folder where downloaded installers wait.
pub const UPDATES_DIR: &str = "updates";
/// The suffix of the checksum file published next to each installer.
pub const CHECKSUM_SUFFIX: &str = ".sha256";
/// The most of a release's notes that is kept, in characters.
const NOTES_LIMIT: usize = 20_000;
/// The only host an installer or checksum may come from.
const DOWNLOAD_HOST: &str = "https://github.com/";
/// How long the release list may take to arrive, in milliseconds.
const LIST_TIMEOUT_MS: u64 = 15_000;
/// How long a download may take, in milliseconds.
const DOWNLOAD_TIMEOUT_MS: u64 = 600_000;
/// The sentence shown when GitHub cannot be reached.
const NO_REPLY: &str = "Couldn't reach GitHub. Check your connection and try again.";
/// The sentence shown when the installer cannot be downloaded.
const DOWNLOAD_FAILED: &str =
    "The update could not be downloaded. Check your connection and try again.";
/// The sentence shown when GitHub answers the release list with something other than the list.
const BAD_LIST: &str = "GitHub did not return the list of releases. Try again later.";
/// The sentence shown when the release has no readable checksum.
const BAD_CHECKSUM: &str = "The update's checksum could not be read. Try again later.";
/// The sentence shown when the downloaded installer does not match its checksum; the file is deleted.
const CHECKSUM_MISMATCH: &str =
    "The downloaded update did not match its checksum, so it was deleted. Try again later.";
/// The sentence shown when the updates folder cannot be made.
const NO_FOLDER: &str = "The update folder could not be created.";

/// A newer release whose installer and checksum are both published.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// The release's version, without the tag prefix.
    pub version: String,
    /// The installer's file name, `Dawsha-Native-Preview-Setup-<version>.exe`.
    pub asset: String,
    /// Where the installer is downloaded from.
    pub installer_url: String,
    /// Where the installer's checksum file is downloaded from.
    pub checksum_url: String,
    /// The release's notes in Markdown, as published; text from the network.
    pub notes: String,
    /// The day the release was published, such as "Nov 27, 2026".
    pub released: Option<String>,
}

/// Fetches the update files. The window implements it with its HTTP client; tests use a fake.
pub trait Download {
    /// The text at `url`, or a sentence saying why it could not be read.
    fn text(&self, url: &str) -> Result<String, String>;
    /// Saves the bytes at `url` into `dest`, or says why it could not.
    fn file(&self, url: &str, dest: &Path) -> Result<(), String>;
}

/// Downloads with ureq.
pub struct UreqDownload;

impl Download for UreqDownload {
    fn text(&self, url: &str) -> Result<String, String> {
        get(url)?
            .into_string()
            .map_err(|_| DOWNLOAD_FAILED.to_string())
    }

    fn file(&self, url: &str, dest: &Path) -> Result<(), String> {
        let mut reader = get(url)?.into_reader();
        let mut out = File::create(dest).map_err(|_| DOWNLOAD_FAILED.to_string())?;
        io::copy(&mut reader, &mut out).map_err(|_| DOWNLOAD_FAILED.to_string())?;
        Ok(())
    }
}

fn get(url: &str) -> Result<ureq::Response, String> {
    ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_millis(DOWNLOAD_TIMEOUT_MS))
        .build()
        .get(url)
        .set("User-Agent", USER_AGENT)
        .call()
        .map_err(|_| DOWNLOAD_FAILED.to_string())
}

/// The installer's file name for a version.
pub fn installer_name(version: &str) -> String {
    format!("Dawsha-Native-Preview-Setup-{version}.exe")
}

/// The request for the release list, without a token.
pub fn releases_request() -> HttpRequest {
    HttpRequest {
        method: HttpMethod::Get,
        url: RELEASES_URL.to_string(),
        headers: vec![
            ("User-Agent".to_string(), USER_AGENT.to_string()),
            (
                "Accept".to_string(),
                "application/vnd.github+json".to_string(),
            ),
        ],
        body: None,
        timeout_ms: LIST_TIMEOUT_MS,
    }
}

/// Asks GitHub for the releases and picks the newer native build, if there is one.
pub fn find_offer(http: &dyn HttpSend, current: &str) -> Result<Option<Offer>, String> {
    let reply = http
        .send(&releases_request())
        .ok_or_else(|| NO_REPLY.to_string())?;
    if reply.status != 200 {
        return Err(BAD_LIST.to_string());
    }
    let releases = reply.body.ok_or_else(|| BAD_LIST.to_string())?;
    Ok(select_release(&releases, current))
}

/// The newest native release newer than `current` that publishes both its installer and its checksum.
pub fn select_release(releases: &Value, current: &str) -> Option<Offer> {
    releases
        .as_array()?
        .iter()
        .filter_map(|release| offer_from(release, current))
        .max_by(|a, b| compare_versions(&a.version, &b.version).unwrap_or(Ordering::Equal))
}

fn offer_from(release: &Value, current: &str) -> Option<Offer> {
    let tag = release.get("tag_name")?.as_str()?;
    let version = tag.strip_prefix(TAG_PREFIX)?;
    if !is_newer(version, current) {
        return None;
    }
    let asset = installer_name(version);
    let assets = release.get("assets")?.as_array()?;
    let installer_url = download_url(assets, &asset)?;
    let checksum_url = download_url(assets, &format!("{asset}{CHECKSUM_SUFFIX}"))?;
    Some(Offer {
        version: version.to_string(),
        asset,
        installer_url,
        checksum_url,
        notes: release
            .get("body")
            .and_then(Value::as_str)
            .map(|body| body.chars().take(NOTES_LIMIT).collect())
            .unwrap_or_default(),
        released: release
            .get("published_at")
            .and_then(Value::as_str)
            .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
            .map(|at| {
                at.with_timezone(&chrono::Local)
                    .format("%b %-d, %Y")
                    .to_string()
            }),
    })
}

fn download_url(assets: &[Value], name: &str) -> Option<String> {
    assets
        .iter()
        .find(|asset| asset.get("name").and_then(Value::as_str) == Some(name))
        .and_then(|asset| asset.get("browser_download_url"))
        .and_then(Value::as_str)
        .filter(|url| url.starts_with(DOWNLOAD_HOST))
        .map(str::to_string)
}

/// Whether `candidate` is a newer dotted version than `current`. A version that does not parse is never newer.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    compare_versions(candidate, current) == Some(Ordering::Greater)
}

fn compare_versions(a: &str, b: &str) -> Option<Ordering> {
    let (a, b) = (parse_version(a)?, parse_version(b)?);
    let width = a.len().max(b.len());
    let padded = |parts: &[u64]| {
        (0..width)
            .map(|i| parts.get(i).copied().unwrap_or(0))
            .collect::<Vec<u64>>()
    };
    Some(padded(&a).cmp(&padded(&b)))
}

fn parse_version(text: &str) -> Option<Vec<u64>> {
    text.split('.')
        .map(|part| part.parse::<u64>().ok())
        .collect()
}

/// The SHA-256 published for `asset` in a checksum file (`<hex>  <name>` per line, or a bare hex digest), in lower case.
pub fn parse_checksum(text: &str, asset: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let digest = parts.next()?;
        let named = parts.next().map(|name| name.trim_start_matches('*'));
        let well_formed = digest.len() == 64 && digest.chars().all(|c| c.is_ascii_hexdigit());
        (well_formed && named.is_none_or(|name| name == asset)).then(|| digest.to_ascii_lowercase())
    })
}

/// The SHA-256 of a file, in lower-case hex.
pub fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Downloads the offer's checksum and installer into `dir`, and keeps the installer only when its SHA-256 matches.
/// A failed download or a mismatch deletes the installer, so a bad file is never offered.
pub fn download_offer(
    download: &dyn Download,
    offer: &Offer,
    dir: &Path,
) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|_| NO_FOLDER.to_string())?;
    let checksum = download.text(&offer.checksum_url)?;
    let expected =
        parse_checksum(&checksum, &offer.asset).ok_or_else(|| BAD_CHECKSUM.to_string())?;
    let installer = dir.join(&offer.asset);
    if let Err(error) = download.file(&offer.installer_url, &installer) {
        discard(&installer);
        return Err(error);
    }
    match sha256_file(&installer) {
        Ok(actual) if actual == expected => Ok(installer),
        _ => {
            discard(&installer);
            Err(CHECKSUM_MISMATCH.to_string())
        }
    }
}

fn discard(path: &Path) {
    let _ = fs::remove_file(path);
}
