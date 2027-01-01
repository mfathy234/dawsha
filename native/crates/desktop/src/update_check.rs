//! The app's updates: finds the newest release from 2.0.0 on on GitHub, downloads its installer, and checks it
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
/// What every release's tag starts with.
pub const TAG_PREFIX: &str = "v";
/// The first version of this app. Older releases are the earlier Dawsha, whose installers this one never runs.
const FIRST_MAJOR: u64 = 2;
/// The User-Agent GitHub expects from API clients.
pub const USER_AGENT: &str = "dawsha-native";
/// The folder inside the native data folder where downloaded installers wait.
pub const UPDATES_DIR: &str = "updates";
/// The suffix of the checksum file published next to each installer.
pub const CHECKSUM_SUFFIX: &str = ".sha256";
/// The most of a release's notes that is kept, in characters.
const NOTES_LIMIT: usize = 20_000;
/// The only address an installer or checksum may come from: this project's own releases.
const RELEASE_PREFIX: &str = "https://github.com/mfathy234/dawsha/releases/download/";
/// The hosts GitHub redirects a release download to.
const REDIRECT_HOSTS: [&str; 2] = [
    "https://objects.githubusercontent.com/",
    "https://release-assets.githubusercontent.com/",
];
/// How many redirects a download may follow.
const MAX_REDIRECTS: usize = 5;
/// How often a download is started again after it arrives damaged or not at all.
const DOWNLOAD_ATTEMPTS: usize = 2;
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

/// Which releases the update check offers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Channel {
    #[default]
    Stable,
    /// Pre-releases too: the newest of both.
    Preview,
}

/// What a check found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// A newer release on the chosen channel.
    pub newer: Option<Offer>,
    /// The newest stable release, when this copy is a preview that the Stable channel has not caught up with.
    /// Installed only when the person asks to go back.
    pub back: Option<Offer>,
}

/// A newer release whose installer and checksum are both published.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// The release's version, without the tag prefix.
    pub version: String,
    /// The installer's file name, `Dawsha-Setup-<version>.exe`.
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

/// Whether a download may go to `url`: this project's releases, or the host GitHub sends them to.
pub fn allowed_download_url(url: &str) -> bool {
    url.starts_with(RELEASE_PREFIX) || REDIRECT_HOSTS.iter().any(|host| url.starts_with(host))
}

/// Follows redirects itself, so that none leaves the allowed addresses.
fn get(url: &str) -> Result<ureq::Response, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_millis(DOWNLOAD_TIMEOUT_MS))
        .redirects(0)
        .https_only(true)
        .build();
    let mut url = url.to_string();
    for _ in 0..=MAX_REDIRECTS {
        if !allowed_download_url(&url) {
            break;
        }
        let response = agent
            .get(&url)
            .set("User-Agent", USER_AGENT)
            .call()
            .map_err(|_| DOWNLOAD_FAILED.to_string())?;
        match response.status() {
            200 => return Ok(response),
            301 | 302 | 303 | 307 | 308 => match response.header("Location") {
                Some(next) => url = next.to_string(),
                None => break,
            },
            _ => break,
        }
    }
    Err(DOWNLOAD_FAILED.to_string())
}

/// The installer's file name for a version.
pub fn installer_name(version: &str) -> String {
    #[cfg(target_os = "macos")]
    {
        let arch = match std::env::consts::ARCH {
            "aarch64" => "arm64",
            "x86_64" => "x64",
            other => other,
        };
        format!("Dawsha-{version}-mac-{arch}.zip")
    }
    #[cfg(not(target_os = "macos"))]
    format!("Dawsha-Setup-{version}.exe")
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

/// Asks GitHub for the releases and picks what the channel offers.
pub fn find_offer(http: &dyn HttpSend, current: &str, channel: Channel) -> Result<Found, String> {
    let reply = http
        .send(&releases_request())
        .ok_or_else(|| NO_REPLY.to_string())?;
    if reply.status != 200 {
        return Err(BAD_LIST.to_string());
    }
    let releases = reply.body.ok_or_else(|| BAD_LIST.to_string())?;
    let newer = select_from(&releases, current, channel);
    let back = (newer.is_none() && channel == Channel::Stable && is_prerelease(current))
        .then(|| select_back(&releases, current))
        .flatten();
    Ok(Found { newer, back })
}

/// The newest stable release newer than `current` that publishes both its installer and its checksum.
pub fn select_release(releases: &Value, current: &str) -> Option<Offer> {
    select_from(releases, current, Channel::Stable)
}

/// The newest release on `channel` that is newer than `current`.
pub fn select_from(releases: &Value, current: &str, channel: Channel) -> Option<Offer> {
    newest(releases, channel, |version| is_newer(version, current))
}

/// The newest stable release older than `current`, for the person's own "go back".
pub fn select_back(releases: &Value, current: &str) -> Option<Offer> {
    newest(releases, Channel::Stable, |version| {
        is_newer(current, version)
    })
}

fn newest(releases: &Value, channel: Channel, wanted: impl Fn(&str) -> bool) -> Option<Offer> {
    releases
        .as_array()?
        .iter()
        .filter_map(|release| offer_from(release, channel, &wanted))
        .max_by(|a, b| compare_versions(&a.version, &b.version).unwrap_or(Ordering::Equal))
}

fn offer_from(release: &Value, channel: Channel, wanted: &impl Fn(&str) -> bool) -> Option<Offer> {
    let tag = release.get("tag_name")?.as_str()?;
    let version = tag.strip_prefix(TAG_PREFIX)?;
    let flag = |name: &str| release.get(name).and_then(Value::as_bool) == Some(true);
    let held_back = channel == Channel::Stable && (flag("prerelease") || is_prerelease(version));
    let earlier_app = parse_version(version).is_none_or(|v| v.core.first() < Some(&FIRST_MAJOR));
    if flag("draft") || held_back || earlier_app || !wanted(version) {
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
        .filter(|url| url.starts_with(RELEASE_PREFIX))
        .map(str::to_string)
}

/// Whether `candidate` is a newer dotted version than `current`. A version that does not parse is never newer.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    compare_versions(candidate, current) == Some(Ordering::Greater)
}

/// Whether the version names a pre-release, such as `1.0.0-preview.2`.
pub fn is_prerelease(version: &str) -> bool {
    version.contains('-')
}

/// One dot-separated part of a pre-release suffix; numbers sort before words.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Number(u64),
    Word(String),
}

struct Version {
    core: Vec<u64>,
    pre: Vec<Part>,
}

fn compare_versions(a: &str, b: &str) -> Option<Ordering> {
    let (a, b) = (parse_version(a)?, parse_version(b)?);
    let width = a.core.len().max(b.core.len());
    let padded = |parts: &[u64]| {
        (0..width)
            .map(|i| parts.get(i).copied().unwrap_or(0))
            .collect::<Vec<u64>>()
    };
    // A release is newer than every pre-release of the same numbers.
    Some(
        padded(&a.core)
            .cmp(&padded(&b.core))
            .then_with(|| a.pre.is_empty().cmp(&b.pre.is_empty()))
            .then_with(|| a.pre.cmp(&b.pre)),
    )
}

fn parse_version(text: &str) -> Option<Version> {
    let (core, pre) = match text.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (text, None),
    };
    let core = core
        .split('.')
        .map(|part| part.parse::<u64>().ok())
        .collect::<Option<Vec<u64>>>()?;
    let pre = match pre {
        None => Vec::new(),
        Some(pre) => pre
            .split('.')
            .map(|part| {
                let plain = !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric());
                plain.then(|| {
                    part.parse()
                        .map_or_else(|_| Part::Word(part.to_string()), Part::Number)
                })
            })
            .collect::<Option<Vec<Part>>>()?,
    };
    Some(Version { core, pre })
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
/// An interrupted or damaged download is deleted and started once more, so a bad file is never offered.
pub fn download_offer(
    download: &dyn Download,
    offer: &Offer,
    dir: &Path,
) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|_| NO_FOLDER.to_string())?;
    let mut result = download_once(download, offer, dir);
    for _ in 1..DOWNLOAD_ATTEMPTS {
        if result.is_ok() {
            break;
        }
        result = download_once(download, offer, dir);
    }
    if result.is_ok() {
        remove_older(dir, &offer.asset);
    }
    result
}

/// Installers of earlier updates are not needed once a newer one is here.
fn remove_older(dir: &Path, keep: &str) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let windows = name.starts_with("Dawsha-Setup-") && name.ends_with(".exe");
        #[cfg(target_os = "macos")]
        let old = windows
            || (name.starts_with("Dawsha-")
                && (name.ends_with("-mac-arm64.zip") || name.ends_with("-mac-x64.zip")));
        #[cfg(not(target_os = "macos"))]
        let old = windows;
        if name != keep && old {
            discard(&entry.path());
        }
    }
}

/// The installer only gets its real name after it matched, so a half file never looks like one.
fn download_once(download: &dyn Download, offer: &Offer, dir: &Path) -> Result<PathBuf, String> {
    let checksum = download.text(&offer.checksum_url)?;
    let expected =
        parse_checksum(&checksum, &offer.asset).ok_or_else(|| BAD_CHECKSUM.to_string())?;
    let installer = dir.join(&offer.asset);
    let part = dir.join(format!("{}.part", offer.asset));
    discard(&installer);
    if let Err(error) = download.file(&offer.installer_url, &part) {
        discard(&part);
        return Err(error);
    }
    match sha256_file(&part) {
        Ok(actual) if actual == expected => fs::rename(&part, &installer)
            .map(|()| installer)
            .map_err(|_| DOWNLOAD_FAILED.to_string()),
        _ => {
            discard(&part);
            Err(CHECKSUM_MISMATCH.to_string())
        }
    }
}

fn discard(path: &Path) {
    let _ = fs::remove_file(path);
}
