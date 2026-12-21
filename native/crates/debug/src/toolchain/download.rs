//! Downloads a pinned archive, checks its size and SHA-256, then unpacks it into place (toolchain/download.ts).
//! Nothing is extracted before the checksum passes.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sha2::{Digest, Sha256};
use url::Url;

use super::archive::extract_archive;
use super::manifest::Artifact;
use super::quarantine::{clear_quarantine, Xattr};

/// The file a finished install is marked with.
pub const MARKER: &str = ".installed";
const CHUNK: usize = 64 * 1024;

/// A response from a download source.
pub struct FetchedBody {
    pub status: u16,
    pub reader: Box<dyn Read + Send>,
}

/// Where archives come from. The app wires in its HTTPS client; tests and `file:` addresses use local files.
pub trait Fetcher: Send + Sync {
    /// Opens `url` for reading.
    fn fetch(&self, url: &str) -> Result<FetchedBody, String>;
}

/// Serves `file:` addresses from disk and refuses everything else.
#[derive(Debug, Default, Clone, Copy)]
pub struct FileFetcher;

impl Fetcher for FileFetcher {
    fn fetch(&self, url: &str) -> Result<FetchedBody, String> {
        if let Ok(parsed) = Url::parse(url) {
            if parsed.scheme() == "file" {
                let path = parsed
                    .to_file_path()
                    .map_err(|_| "The file URL could not be read.".to_string())?;
                let file = File::open(path).map_err(|error| error.to_string())?;
                return Ok(FetchedBody {
                    status: 200,
                    reader: Box::new(file),
                });
            }
        }
        if url.starts_with("https://") {
            return Err("Downloads are not available in this build.".to_string());
        }
        Err("Downloads must use https.".to_string())
    }
}

/// Fetches local fixtures and pinned archives over HTTPS.
#[derive(Debug, Default, Clone, Copy)]
pub struct HttpsFetcher;

impl Fetcher for HttpsFetcher {
    fn fetch(&self, address: &str) -> Result<FetchedBody, String> {
        let parsed = Url::parse(address).map_err(|_| "The download URL is invalid.".to_string())?;
        if parsed.scheme() == "file" {
            return FileFetcher.fetch(address);
        }
        if parsed.scheme() != "https" {
            return Err("Downloads must use https.".to_string());
        }

        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(600))
            .redirects(0)
            .build();
        let mut current = parsed;
        for _ in 0..=10 {
            match agent.get(current.as_str()).call() {
                Ok(response) => {
                    return Ok(FetchedBody {
                        status: response.status(),
                        reader: Box::new(response.into_reader()),
                    });
                }
                Err(ureq::Error::Status(status, response)) => {
                    if !is_redirect(status) {
                        return Ok(FetchedBody {
                            status,
                            reader: Box::new(response.into_reader()),
                        });
                    }
                    let Some(location) = response.header("Location") else {
                        return Ok(FetchedBody {
                            status,
                            reader: Box::new(response.into_reader()),
                        });
                    };
                    current = validate_redirect_target(current.as_str(), location)?;
                }
                Err(ureq::Error::Transport(_)) => {
                    return Err("The download could not be reached.".to_string());
                }
            }
        }
        Err("The download server redirected too many times.".to_string())
    }
}

fn is_redirect(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

/// Resolves a redirect and rejects targets that leave HTTPS.
pub fn validate_redirect_target(base: &str, location: &str) -> Result<Url, String> {
    let base = Url::parse(base).map_err(|_| "The download URL is invalid.".to_string())?;
    let target = base
        .join(location)
        .map_err(|_| "The download redirect URL is invalid.".to_string())?;
    if target.scheme() != "https" {
        return Err("Downloads must use https.".to_string());
    }
    Ok(target)
}

/// Why an install stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadError(pub String);

fn hex(digest: &[u8]) -> String {
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn remove_quietly(file: &Path) {
    let _ = fs::remove_file(file);
}

/// Downloads to `file`, hashing as it goes; a wrong size or sum deletes the file and fails.
pub fn download_verified(
    artifact: &Artifact,
    file: &Path,
    fetcher: &dyn Fetcher,
    cancel: &AtomicBool,
    progress: &dyn Fn(u8),
) -> Result<(), DownloadError> {
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).map_err(|error| DownloadError(error.to_string()))?;
    }
    let mut body = fetcher.fetch(&artifact.url).map_err(DownloadError)?;
    if body.status != 200 {
        return Err(DownloadError(format!(
            "The download server answered {}.",
            body.status
        )));
    }
    let mut out = File::create(file).map_err(|error| DownloadError(error.to_string()))?;
    let mut hasher = Sha256::new();
    let mut received: u64 = 0;
    let mut buffer = vec![0u8; CHUNK];
    let limit = (artifact.size as f64 * 1.1) as u64 + 4096;
    let result: Result<(), DownloadError> = loop {
        if cancel.load(Ordering::SeqCst) {
            break Err(DownloadError("Cancelled.".to_string()));
        }
        let read = match body.reader.read(&mut buffer) {
            Ok(0) => break Ok(()),
            Ok(read) => read,
            Err(error) => break Err(DownloadError(error.to_string())),
        };
        received += read as u64;
        if received > limit {
            break Err(DownloadError(
                "The download is larger than expected.".to_string(),
            ));
        }
        hasher.update(&buffer[..read]);
        if let Err(error) = out.write_all(&buffer[..read]) {
            break Err(DownloadError(error.to_string()));
        }
        let percent = (received * 100)
            .checked_div(artifact.size)
            .unwrap_or(99)
            .min(99);
        progress(percent as u8);
    };
    if let Err(error) = result {
        drop(out);
        remove_quietly(file);
        return Err(error);
    }
    drop(out);
    if received != artifact.size || hex(&hasher.finalize()) != artifact.sha256 {
        remove_quietly(file);
        return Err(DownloadError(
            "The download did not match its checksum and was discarded.".to_string(),
        ));
    }
    Ok(())
}

/// What an install runs with: the source, the cancel flag, the platform and its quarantine tool, and progress.
pub struct InstallOptions<'a> {
    pub fetcher: &'a dyn Fetcher,
    pub cancel: &'a AtomicBool,
    pub platform: &'a str,
    pub xattr: &'a Xattr,
    /// Called with the percentage and whether the download has finished (verifying).
    pub progress: &'a dyn Fn(u8, bool),
}

/// Downloads, verifies, then extracts into `<final>.partial` and renames it into place. The temporary archive is always removed.
pub fn install_artifact(
    artifact: &Artifact,
    final_dir: &Path,
    options: &InstallOptions<'_>,
) -> Result<(), DownloadError> {
    let staging = PathBuf::from(format!("{}.partial", final_dir.display()));
    let archive = PathBuf::from(format!("{}.download", final_dir.display()));
    let _ = fs::remove_dir_all(&staging);
    let outcome = install_into(artifact, final_dir, &staging, &archive, options);
    remove_quietly(&archive);
    let _ = fs::remove_dir_all(&staging);
    outcome
}

fn install_into(
    artifact: &Artifact,
    final_dir: &Path,
    staging: &Path,
    archive: &Path,
    options: &InstallOptions<'_>,
) -> Result<(), DownloadError> {
    let progress = options.progress;
    download_verified(
        artifact,
        archive,
        options.fetcher,
        options.cancel,
        &|percent| progress(percent, false),
    )?;
    progress(99, true);
    fs::create_dir_all(staging).map_err(|error| DownloadError(error.to_string()))?;
    let files =
        extract_archive(archive, staging, artifact.kind, &artifact.root).map_err(DownloadError)?;
    if files == 0 {
        return Err(DownloadError("The download held no files.".to_string()));
    }
    clear_quarantine(staging, options.platform, options.xattr);
    fs::write(
        staging.join(MARKER),
        format!("{{\"sha256\":\"{}\"}}", artifact.sha256),
    )
    .map_err(|error| DownloadError(error.to_string()))?;
    let _ = fs::remove_dir_all(final_dir);
    fs::rename(staging, final_dir).map_err(|error| DownloadError(error.to_string()))
}
