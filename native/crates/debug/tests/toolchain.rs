//! Toolchain installs from local archives only: traversal-safe extraction, zip and tar.gz unpacking, checksum refusal, and the service's status and debugger choice.

mod common;

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use common::temp_folder;
use dawsha_debug::model::{DebugEvent, ToolchainId};
use dawsha_debug::toolchain::archive::{entry_target, extract_archive};
use dawsha_debug::toolchain::download::{
    download_verified, install_artifact, validate_redirect_target, Fetcher, FileFetcher,
    HttpsFetcher, InstallOptions, MARKER,
};
use dawsha_debug::toolchain::manifest::{
    artifact_for, platform_key, spec_of, ArchiveKind, Artifact,
};
use dawsha_debug::toolchain::quarantine::system_xattr;
use dawsha_debug::toolchain::{FakeArchive, Toolchain, ToolchainOptions, ToolchainService};
use flate2::write::GzEncoder;
use flate2::Compression;
use sha2::{Digest, Sha256};

fn zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in entries {
        let offset = out.len() as u32;
        let size = data.len() as u32;
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name.len() as u16).to_le_bytes());
        central.extend_from_slice(&[0; 12]);
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend(central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    out
}

fn tar_gz_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut tar = Vec::new();
    for (name, data) in entries {
        let mut header = [0u8; 512];
        header[..name.len()].copy_from_slice(name.as_bytes());
        header[100..107].copy_from_slice(b"0000755");
        let size = format!("{:011o}", data.len());
        header[124..135].copy_from_slice(size.as_bytes());
        header[156] = b'0';
        tar.extend_from_slice(&header);
        tar.extend_from_slice(data);
        let padding = (512 - data.len() % 512) % 512;
        tar.extend(std::iter::repeat_n(0u8, padding));
    }
    tar.extend(std::iter::repeat_n(0u8, 1024));
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(&tar).expect("gzip");
    encoder.finish().expect("gzip finish")
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn write_file(path: &Path, bytes: &[u8]) -> PathBuf {
    fs::write(path, bytes).expect("write fixture");
    path.to_path_buf()
}

fn file_url(path: &Path) -> String {
    url::Url::from_file_path(path)
        .map(|value| value.to_string())
        .unwrap_or_default()
}

#[test]
fn entries_outside_the_root_are_never_written() {
    let dest = temp_folder("entry-target");
    assert!(entry_target(&dest, "netcoredbg/../../evil.dll", "netcoredbg/").is_none());
    assert!(entry_target(&dest, "netcoredbg/a.dll", "netcoredbg/").is_some());
    assert!(entry_target(&dest, "other/a.dll", "netcoredbg/").is_none());
    assert!(entry_target(&dest, "netcoredbg/C:/evil.dll", "netcoredbg/").is_none());
    assert!(entry_target(&dest, "netcoredbg/folder/", "netcoredbg/").is_none());
    assert!(entry_target(&dest, "netcoredbg\\win\\a.exe", "netcoredbg/").is_some());
}

#[test]
fn zip_extraction_keeps_only_the_root_folder() {
    let root = temp_folder("zip-extract");
    let archive = write_file(
        &root.join("pkg.zip"),
        &zip_bytes(&[
            ("netcoredbg/netcoredbg.exe", b"binary"),
            ("readme.txt", b"skip"),
            ("netcoredbg/اسم.dll", b"dll"),
        ]),
    );
    let dest = root.join("out");
    fs::create_dir_all(&dest).expect("dest");
    let written =
        extract_archive(&archive, &dest, ArchiveKind::Zip, "netcoredbg/").expect("extract");
    assert_eq!(written, 2);
    assert_eq!(
        fs::read(dest.join("netcoredbg.exe")).expect("exe"),
        b"binary"
    );
    assert!(dest.join("اسم.dll").is_file());
    assert!(!dest.join("readme.txt").exists());
}

#[test]
fn tar_gz_extraction_keeps_only_the_root_folder() {
    let root = temp_folder("tgz-extract");
    let archive = write_file(
        &root.join("pkg.tgz"),
        &tar_gz_bytes(&[
            ("netcoredbg/netcoredbg", b"elf"),
            ("docs/notes.md", b"skip"),
        ]),
    );
    let dest = root.join("out");
    fs::create_dir_all(&dest).expect("dest");
    let written =
        extract_archive(&archive, &dest, ArchiveKind::Tgz, "netcoredbg/").expect("extract");
    assert_eq!(written, 1);
    assert_eq!(fs::read(dest.join("netcoredbg")).expect("binary"), b"elf");
}

#[test]
fn damaged_zip_is_refused_with_a_message() {
    let root = temp_folder("zip-damaged");
    let archive = write_file(&root.join("bad.zip"), b"this is not a zip file at all");
    let error = extract_archive(&archive, &root, ArchiveKind::Zip, "").expect_err("refused");
    assert!(error.contains("zip"));
}

#[test]
fn download_with_a_wrong_checksum_is_discarded() {
    let root = temp_folder("checksum");
    let payload = zip_bytes(&[("SharpDbg.Cli.dll", b"x")]);
    let source = write_file(&root.join("source.zip"), &payload);
    let artifact = Artifact {
        url: file_url(&source),
        sha256: "0".repeat(64),
        size: payload.len() as u64,
        kind: ArchiveKind::Zip,
        root: String::new(),
    };
    let target = root.join("download.zip");
    let cancel = AtomicBool::new(false);
    let error = download_verified(&artifact, &target, &FileFetcher, &cancel, &|_| {})
        .expect_err("checksum");
    assert_eq!(
        error.0,
        "The download did not match its checksum and was discarded."
    );
    assert!(!target.exists());
}

#[test]
fn file_fetcher_refuses_https_downloads() {
    let root = temp_folder("https-refused");
    let artifact = Artifact {
        url: "https://example.invalid/tool.zip".into(),
        sha256: "0".repeat(64),
        size: 10,
        kind: ArchiveKind::Zip,
        root: String::new(),
    };
    let cancel = AtomicBool::new(false);
    let error = download_verified(
        &artifact,
        &root.join("x.zip"),
        &FileFetcher,
        &cancel,
        &|_| {},
    )
    .expect_err("refused");
    assert_eq!(error.0, "Downloads are not available in this build.");
}

#[test]
fn https_fetcher_reads_a_local_file_url_fixture() {
    let root = temp_folder("https-fetcher-file");
    let source = write_file(&root.join("toolchain archive.zip"), b"local fixture");
    let url = url::Url::from_file_path(&source)
        .map(|value| value.to_string())
        .expect("file URL");

    let mut body = HttpsFetcher.fetch(&url).expect("read local fixture");
    let mut contents = Vec::new();
    body.reader
        .read_to_end(&mut contents)
        .expect("read fixture bytes");

    assert_eq!(body.status, 200);
    assert_eq!(contents, b"local fixture");
}

#[test]
fn https_fetcher_refuses_non_https_urls_and_http_redirects() {
    assert!(HttpsFetcher
        .fetch("http://127.0.0.1:1/archive.zip")
        .is_err());
    let redirect = validate_redirect_target(
        "https://example.test/archive.zip",
        "http://127.0.0.1/archive.zip",
    );
    assert!(redirect.is_err());
}

#[test]
fn cancelled_download_says_cancelled_and_leaves_nothing() {
    let root = temp_folder("cancel-download");
    let payload = zip_bytes(&[("a.dll", b"x")]);
    let source = write_file(&root.join("source.zip"), &payload);
    let artifact = Artifact {
        url: file_url(&source),
        sha256: sha256_hex(&payload),
        size: payload.len() as u64,
        kind: ArchiveKind::Zip,
        root: String::new(),
    };
    let cancel = AtomicBool::new(true);
    let target = root.join("download.zip");
    let error = download_verified(&artifact, &target, &FileFetcher, &cancel, &|_| {})
        .expect_err("cancelled");
    assert_eq!(error.0, "Cancelled.");
    assert!(!target.exists());
}

#[test]
fn verified_install_is_marked_and_moved_into_place() {
    let root = temp_folder("install-artifact");
    let payload = zip_bytes(&[("pkg/SharpDbg.Cli.dll", b"dll-bytes")]);
    let source = write_file(&root.join("source.zip"), &payload);
    let artifact = Artifact {
        url: file_url(&source),
        sha256: sha256_hex(&payload),
        size: payload.len() as u64,
        kind: ArchiveKind::Zip,
        root: "pkg/".into(),
    };
    let final_dir = root.join("sharpdbg").join("1.0.0");
    let cancel = AtomicBool::new(false);
    let xattr = |_: &str, _: &[String]| {};
    let progress = |_: u8, _: bool| {};
    let options = InstallOptions {
        fetcher: &FileFetcher,
        cancel: &cancel,
        platform: "win32",
        xattr: &xattr,
        progress: &progress,
    };
    install_artifact(&artifact, &final_dir, &options).expect("install");
    assert!(final_dir.join("SharpDbg.Cli.dll").is_file());
    assert!(final_dir.join(MARKER).is_file());
    assert!(!root.join("sharpdbg").join("1.0.0.partial").exists());
}

#[test]
fn service_reports_missing_tool_then_installed_after_a_local_install() {
    let root = temp_folder("service-install");
    let payload = zip_bytes(&[("SharpDbg.Cli.dll", b"fake-debugger")]);
    let source = write_file(&root.join("fixture.zip"), &payload);
    let events: Arc<Mutex<Vec<DebugEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&events);
    let options = ToolchainOptions {
        dir: root.join("toolchains"),
        fetcher: Arc::new(FileFetcher),
        platform: "win32".into(),
        arch: "x64".into(),
        dotnet_runtimes: Arc::new(|| vec![8]),
        fake_installed: false,
        fake_sharpdbg: Some(FakeArchive {
            path: source,
            sha256: sha256_hex(&payload),
            size: payload.len() as u64,
        }),
        emit: Arc::new(move |event| sink.lock().expect("events").push(event)),
        xattr: Arc::new(system_xattr),
    };
    let service = ToolchainService::new(options);
    assert!(!service.status(ToolchainId::SharpDbg).installed);
    assert!(service.location(ToolchainId::SharpDbg).is_none());
    let installed = service.install(ToolchainId::SharpDbg).expect("install");
    assert!(installed.installed);
    let place = service.location(ToolchainId::SharpDbg).expect("location");
    assert!(place.entry.ends_with("SharpDbg.Cli.dll"));
    assert!(events.lock().expect("events").iter().any(|event| matches!(
        event,
        DebugEvent::Toolchain {
            state: dawsha_debug::model::ToolchainState::Installed,
            ..
        }
    )));
}

#[test]
fn dotnet_debugger_prefers_sharpdbg_on_dotnet_10_and_netcoredbg_older() {
    let root = temp_folder("dotnet-choice");
    let make = |runtimes: Vec<u32>| {
        ToolchainService::new(ToolchainOptions {
            dir: root.join("toolchains"),
            fetcher: Arc::new(FileFetcher),
            platform: "win32".into(),
            arch: "x64".into(),
            dotnet_runtimes: Arc::new(move || runtimes.clone()),
            fake_installed: false,
            fake_sharpdbg: None,
            emit: Arc::new(|_| {}),
            xattr: Arc::new(system_xattr),
        })
    };
    assert_eq!(make(vec![10, 8]).dotnet_debugger(), ToolchainId::SharpDbg);
    assert_eq!(make(vec![8]).dotnet_debugger(), ToolchainId::NetCoreDbg);
}

#[test]
fn install_refuses_a_platform_without_a_pinned_archive() {
    let root = temp_folder("unsupported-platform");
    let service = ToolchainService::new(ToolchainOptions {
        dir: root.join("toolchains"),
        fetcher: Arc::new(FileFetcher),
        platform: "freebsd".into(),
        arch: "x64".into(),
        dotnet_runtimes: Arc::new(Vec::new),
        fake_installed: false,
        fake_sharpdbg: None,
        emit: Arc::new(|_| {}),
        xattr: Arc::new(system_xattr),
    });
    let error = service
        .install(ToolchainId::NetCoreDbg)
        .expect_err("unsupported");
    assert!(error.contains("not available for this platform"));
}

#[test]
fn manifest_pins_every_tool_and_platform_key_is_stable() {
    assert_eq!(platform_key("win32", "x64"), platform_key("win32", "x64"));
    for tool in [
        ToolchainId::SharpDbg,
        ToolchainId::JsDebug,
        ToolchainId::DebugPy,
    ] {
        let spec = spec_of(tool);
        assert!(!spec.version.is_empty());
    }
    assert!(artifact_for(spec_of(ToolchainId::NetCoreDbg), "win32-x64").is_some());
    assert!(artifact_for(spec_of(ToolchainId::NetCoreDbg), "freebsd-x64").is_none());
}
