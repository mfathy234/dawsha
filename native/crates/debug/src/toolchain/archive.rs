//! Unpacks zip and tar.gz archives with the standard library and flate2 alone (toolchain/archive.ts).
//! Paths that leave the destination are skipped, links are never created, and size limits stop an oversized archive early.

use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use flate2::read::{DeflateDecoder, GzDecoder};

use super::manifest::ArchiveKind;

const MAX_ENTRIES: usize = 20_000;
const MAX_TOTAL: u64 = 600 * 1024 * 1024;
const TOO_BIG: &str = "The archive is larger than expected.";

struct Entry {
    path: String,
    data: Vec<u8>,
    mode: u32,
}

/// The path inside `dest` an archive entry lands on, or None when it is outside `root`, a folder, or would escape `dest`.
pub fn entry_target(dest: &Path, name: &str, root: &str) -> Option<PathBuf> {
    let clean = name.replace('\\', "/");
    if !clean.starts_with(root) || clean.ends_with('/') {
        return None;
    }
    let rest = &clean[root.len()..];
    if rest.is_empty() || rest.starts_with('/') || rest.as_bytes().get(1) == Some(&b':') {
        return None;
    }
    let parts: Vec<&str> = rest.split('/').collect();
    if parts.iter().any(|part| part.is_empty() || *part == "..") {
        return None;
    }
    let mut target = dest.to_path_buf();
    for part in parts {
        target.push(part);
    }
    if target
        .components()
        .any(|c| matches!(c, Component::ParentDir))
        || !target.starts_with(dest)
    {
        return None;
    }
    Some(target)
}

fn read_u16(bytes: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?) as usize)
}

fn read_u32(bytes: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize)
}

fn inflate(raw: &[u8], cap: u64) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    DeflateDecoder::new(raw)
        .take(cap + 1)
        .read_to_end(&mut out)
        .map_err(|error| error.to_string())?;
    if out.len() as u64 > cap {
        return Err(TOO_BIG.to_string());
    }
    Ok(out)
}

/// Every stored or deflated file of a zip, read from its central directory.
fn zip_entries(
    bytes: &[u8],
    wanted: &dyn Fn(&str) -> bool,
    budget: &mut u64,
) -> Result<Vec<Entry>, String> {
    let damaged = || "The zip archive is damaged.".to_string();
    let end = (0..=bytes.len().saturating_sub(22))
        .rev()
        .take(65_557)
        .find(|&at| read_u32(bytes, at) == Some(0x0605_4b50));
    let Some(eocd) = end else {
        return Err("The download is not a zip archive.".to_string());
    };
    let count = read_u16(bytes, eocd + 10).ok_or_else(damaged)?;
    let mut at = read_u32(bytes, eocd + 16).ok_or_else(damaged)?;
    if count > MAX_ENTRIES {
        return Err("The archive has too many files.".to_string());
    }
    let mut out = Vec::new();
    for _ in 0..count {
        if read_u32(bytes, at) != Some(0x0201_4b50) {
            return Err(damaged());
        }
        let method = read_u16(bytes, at + 10).ok_or_else(damaged)?;
        let packed = read_u32(bytes, at + 20).ok_or_else(damaged)?;
        let declared = read_u32(bytes, at + 24).ok_or_else(damaged)?;
        let name_len = read_u16(bytes, at + 28).ok_or_else(damaged)?;
        let extra_len = read_u16(bytes, at + 30).ok_or_else(damaged)?;
        let comment_len = read_u16(bytes, at + 32).ok_or_else(damaged)?;
        let external = read_u32(bytes, at + 38).ok_or_else(damaged)?;
        let local = read_u32(bytes, at + 42).ok_or_else(damaged)?;
        let path =
            String::from_utf8_lossy(bytes.get(at + 46..at + 46 + name_len).ok_or_else(damaged)?)
                .to_string();
        at += 46 + name_len + extra_len + comment_len;
        if path.ends_with('/') || !wanted(&path) {
            continue;
        }
        if read_u32(bytes, local) != Some(0x0403_4b50) {
            return Err(damaged());
        }
        if method != 0 && method != 8 {
            return Err("The zip archive uses an unsupported compression.".to_string());
        }
        let cap = (*budget).min(MAX_TOTAL);
        if declared as u64 > cap {
            return Err(TOO_BIG.to_string());
        }
        let start = local
            + 30
            + read_u16(bytes, local + 26).ok_or_else(damaged)?
            + read_u16(bytes, local + 28).ok_or_else(damaged)?;
        let raw = bytes.get(start..start + packed).ok_or_else(damaged)?;
        let data = if method == 0 {
            if raw.len() as u64 > cap {
                return Err(TOO_BIG.to_string());
            }
            raw.to_vec()
        } else {
            inflate(raw, cap)?
        };
        *budget = budget
            .checked_sub(data.len() as u64)
            .ok_or_else(|| TOO_BIG.to_string())?;
        out.push(Entry {
            path,
            data,
            mode: ((external >> 16) & 0o777) as u32,
        });
    }
    Ok(out)
}

fn octal(block: &[u8]) -> Option<usize> {
    let text: String = block
        .iter()
        .take_while(|byte| **byte != 0)
        .map(|byte| *byte as char)
        .collect();
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Some(0);
    }
    usize::from_str_radix(trimmed, 8).ok()
}

fn text_of(block: &[u8]) -> String {
    block
        .iter()
        .take_while(|byte| **byte != 0)
        .map(|byte| *byte as char)
        .collect()
}

/// Every regular file of a tar stream (already inflated), honouring pax `path` records.
fn tar_entries(
    data: &[u8],
    wanted: &dyn Fn(&str) -> bool,
    budget: &mut u64,
) -> Result<Vec<Entry>, String> {
    let mut out = Vec::new();
    let mut at = 0usize;
    let mut pax: Option<String> = None;
    let mut seen = 0usize;
    while at + 512 <= data.len() {
        let block = &data[at..at + 512];
        if block.iter().all(|byte| *byte == 0) {
            break;
        }
        seen += 1;
        if seen > MAX_ENTRIES {
            return Err("The archive has too many files.".to_string());
        }
        let size = octal(&block[124..136]).ok_or_else(|| "The archive is damaged.".to_string())?;
        let kind = block[156] as char;
        let kind = if block[156] == 0 { '0' } else { kind };
        let base = text_of(&block[0..100]);
        let prefix = text_of(&block[345..500]);
        let path = pax.take().unwrap_or_else(|| {
            if prefix.is_empty() {
                base
            } else {
                format!("{prefix}/{base}")
            }
        });
        let mode = u32::try_from(octal(&block[100..108]).unwrap_or(0)).unwrap_or(0) & 0o777;
        let body_start = at + 512;
        let body = data
            .get(body_start..body_start + size)
            .ok_or_else(|| "The archive is damaged.".to_string())?;
        if kind == 'x' {
            pax = pax_path(body);
        } else if kind == '0' && wanted(&path) {
            if size as u64 > *budget {
                return Err(TOO_BIG.to_string());
            }
            *budget -= size as u64;
            out.push(Entry {
                path,
                data: body.to_vec(),
                mode,
            });
        }
        at = body_start + size.div_ceil(512) * 512;
    }
    Ok(out)
}

/// The `path=` record of a pax header body.
fn pax_path(body: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(body);
    text.lines().find_map(|line| {
        line.split_once(" path=")
            .map(|(_, value)| value.to_string())
    })
}

fn gunzip(bytes: &[u8], cap: u64) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    GzDecoder::new(bytes)
        .take(cap + 1)
        .read_to_end(&mut out)
        .map_err(|error| format!("The download is not a valid archive: {error}"))?;
    if out.len() as u64 > cap {
        return Err(TOO_BIG.to_string());
    }
    Ok(out)
}

/// Unpacks `archive` into `dest`, keeping only entries under `root`. Returns how many files were written.
pub fn extract_archive(
    archive: &Path,
    dest: &Path,
    kind: ArchiveKind,
    root: &str,
) -> Result<usize, String> {
    let bytes = fs::read(archive).map_err(|error| error.to_string())?;
    let wanted = |name: &str| entry_target(dest, name, root).is_some();
    let mut budget = MAX_TOTAL;
    let entries = match kind {
        ArchiveKind::Zip => zip_entries(&bytes, &wanted, &mut budget)?,
        ArchiveKind::Tgz => {
            let inflated = gunzip(&bytes, MAX_TOTAL)?;
            tar_entries(&inflated, &wanted, &mut budget)?
        }
    };
    let mut written = 0;
    for entry in entries {
        let Some(target) = entry_target(dest, &entry.path, root) else {
            continue;
        };
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fs::write(&target, &entry.data).map_err(|error| error.to_string())?;
        set_executable(&target, entry.mode);
        written += 1;
    }
    Ok(written)
}

#[cfg(unix)]
fn set_executable(target: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    if mode & 0o111 != 0 {
        let _ = fs::set_permissions(target, fs::Permissions::from_mode(mode | 0o100));
    }
}

#[cfg(not(unix))]
fn set_executable(_target: &Path, _mode: u32) {}
