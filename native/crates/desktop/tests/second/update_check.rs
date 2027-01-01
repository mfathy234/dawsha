use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::update_check::{
    allowed_download_url, download_offer, installer_name, parse_checksum, select_back, select_from,
    select_release, Channel, Download, Offer,
};
use dawsha_desktop::updates::{UpdateMode, UpdateStatus};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
const HELLO_SHA256: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
const DOWNLOAD_HOST: &str = "https://github.com/mfathy234/dawsha/releases/download/";

#[cfg(target_os = "macos")]
#[test]
fn mac_update_modes_use_bundle_location_and_writability() {
    use dawsha_desktop::updates::mac_mode;
    assert_eq!(
        mac_mode(
            Path::new("/Apps/My Dawsha.app/Contents/MacOS/dawsha-native"),
            true
        ),
        UpdateMode::Installed
    );
    assert_eq!(
        mac_mode(
            Path::new("/Apps/My Dawsha.app/Contents/MacOS/dawsha-native"),
            false
        ),
        UpdateMode::Portable
    );
    assert_eq!(
        mac_mode(
            Path::new("/private/AppTranslocation/a/Dawsha.app/Contents/MacOS/dawsha-native"),
            true
        ),
        UpdateMode::Portable
    );
    assert_eq!(
        mac_mode(
            Path::new("/work/target/Dawsha.app/Contents/MacOS/dawsha-native"),
            true
        ),
        UpdateMode::Dev
    );
    assert_eq!(
        mac_mode(Path::new("/work/dawsha-native"), true),
        UpdateMode::Dev
    );
}

#[cfg(target_os = "macos")]
#[test]
fn mac_update_helper_swaps_rolls_back_and_waits() {
    use dawsha_desktop::mac_install::HELPER;
    use std::process::Command;

    let root = scratch("mac helper ' space");
    let old = root.join("Renamed ' Dawsha.app");
    let stage = root.join(".stage ' space");
    let new = stage.join("Dawsha.app");
    fn bundle(path: &Path, marker: &str) {
        fs::create_dir_all(path.join("Contents/MacOS")).unwrap();
        fs::write(
            path.join("Contents/MacOS/dawsha-native"),
            "#!/bin/sh\nexit 0\n",
        )
        .unwrap();
        fs::write(path.join("marker"), marker).unwrap();
    }
    fn run(stage: &Path, old: &Path, pid: u32, wait: &str) -> bool {
        Command::new("/bin/sh")
            .args(["-c", HELPER, "dawsha-update"])
            .arg(stage)
            .arg(old)
            .arg(pid.to_string())
            .args(["false", wait])
            .status()
            .unwrap()
            .success()
    }
    bundle(&old, "old");
    bundle(&new, "new");
    let mut exited = Command::new("/usr/bin/true").spawn().unwrap();
    let pid = exited.id();
    exited.wait().unwrap();
    assert!(run(&stage, &old, pid, "1"));
    assert_eq!(fs::read_to_string(old.join("marker")).unwrap(), "new");
    fs::create_dir_all(&stage).unwrap();
    assert!(!run(&stage, &old, pid, "1"));
    assert_eq!(fs::read_to_string(old.join("marker")).unwrap(), "new");
    bundle(&new, "later");
    assert!(!run(&stage, &old, std::process::id(), "1"));
    assert_eq!(fs::read_to_string(old.join("marker")).unwrap(), "new");
    fs::remove_dir_all(root).unwrap();
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-desktop-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp folder");
    dir
}

fn asset(name: &str, host: &str) -> Value {
    json!({"name": name, "browser_download_url": format!("{host}{name}")})
}

fn native_release(version: &str) -> Value {
    let installer = installer_name(version);
    json!({
        "tag_name": format!("v{version}"),
        "assets": [
            asset(&installer, DOWNLOAD_HOST),
            asset(&format!("{installer}.sha256"), DOWNLOAD_HOST),
        ],
    })
}

#[test]
#[cfg(target_os = "macos")]
fn mac_release_uses_the_current_architecture_zip() {
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        other => panic!("unsupported architecture: {other}"),
    };
    assert_eq!(
        installer_name("2.3.0"),
        format!("Dawsha-2.3.0-mac-{arch}.zip")
    );
}

#[test]
#[cfg(target_os = "macos")]
fn a_release_without_a_mac_zip_is_not_offered() {
    let release = json!([{"tag_name": "v2.3.0", "assets": [
        asset("Dawsha-Setup-2.3.0.exe", DOWNLOAD_HOST),
        asset("Dawsha-Setup-2.3.0.exe.sha256", DOWNLOAD_HOST)
    ]}]);
    assert!(select_release(&release, "2.1.0").is_none());
}

fn release_list() -> Value {
    let mut without_checksum = native_release("2.3.0");
    without_checksum["assets"] = json!([asset(&installer_name("2.3.0"), DOWNLOAD_HOST)]);
    let mut foreign_host = native_release("2.4.0");
    foreign_host["assets"][0]["browser_download_url"] =
        json!("https://example.com/Dawsha-Setup-2.4.0.exe");
    json!([
        {"tag_name": "desktop-v9.9.9", "assets": []},
        {"tag_name": "v2.0.0", "assets": []},
        native_release("2.1.0"),
        native_release("2.9.0"),
        native_release("2.10.0"),
        without_checksum,
        foreign_host,
    ])
}

struct FakeDownload {
    checksum: Result<String, String>,
    installer: Result<Vec<u8>, String>,
}

impl Download for FakeDownload {
    fn text(&self, _url: &str) -> Result<String, String> {
        self.checksum.clone()
    }

    fn file(&self, _url: &str, dest: &Path) -> Result<(), String> {
        let bytes = self.installer.clone()?;
        fs::write(dest, bytes).map_err(|error| error.to_string())
    }
}

fn offer(version: &str) -> Offer {
    Offer {
        version: version.to_string(),
        asset: installer_name(version),
        installer_url: format!("{DOWNLOAD_HOST}v{version}/{}", installer_name(version)),
        checksum_url: format!(
            "{DOWNLOAD_HOST}v{version}/{}.sha256",
            installer_name(version)
        ),
        notes: String::new(),
        released: None,
    }
}

#[test]
fn only_releases_newer_than_this_build_are_offered() {
    let picked = select_release(&release_list(), "2.1.0").expect("a newer build");
    assert_eq!(
        picked.version, "2.10.0",
        "versions compare by number, not text"
    );
    assert_eq!(picked.asset, installer_name("2.10.0"));
    assert!(picked.installer_url.starts_with(DOWNLOAD_HOST));
    assert!(picked
        .checksum_url
        .ends_with(&format!("{}.sha256", picked.asset)));
}

#[test]
fn a_release_without_its_checksum_or_from_another_host_is_skipped() {
    let only_broken = json!([
        {"tag_name": "v0.3.0", "assets": [asset(&installer_name("2.3.0"), DOWNLOAD_HOST)]},
        {"tag_name": "v0.4.0", "assets": [
            asset(&installer_name("2.4.0"), "https://example.com/"),
            asset(&format!("{}.sha256", installer_name("2.4.0")), "https://example.com/")
        ]},
    ]);
    assert!(select_release(&only_broken, "2.1.0").is_none());
}

#[test]
fn a_checksum_for_another_file_or_a_broken_one_is_refused() {
    let other = format!("{HELLO_SHA256}  Dawsha-Setup-2.1.0.exe");
    assert!(parse_checksum(&other, "Dawsha-Setup-2.2.0.exe").is_none());
    assert!(parse_checksum("not a digest", "Dawsha-Setup-2.2.0.exe").is_none());
    assert!(parse_checksum("", "Dawsha-Setup-2.2.0.exe").is_none());
}

#[test]
fn a_matching_installer_is_kept_in_the_updates_folder_even_with_an_arabic_name() {
    let dir = scratch("keep").join("تحديثات");
    let download = FakeDownload {
        checksum: Ok(format!("{HELLO_SHA256}  {}", installer_name("2.2.0"))),
        installer: Ok(b"hello".to_vec()),
    };
    let path = download_offer(&download, &offer("2.2.0"), &dir).expect("the download checks out");
    assert_eq!(path, dir.join(installer_name("2.2.0")));
    assert_eq!(fs::read(&path).expect("kept"), b"hello");
}

#[test]
fn a_bad_hash_deletes_the_installer_and_says_so_plainly() {
    let dir = scratch("bad-hash");
    let download = FakeDownload {
        checksum: Ok(format!("{EMPTY_SHA256}  {}", installer_name("2.2.0"))),
        installer: Ok(b"hello".to_vec()),
    };
    let error =
        download_offer(&download, &offer("2.2.0"), &dir).expect_err("the hash does not match");
    assert!(error.contains("checksum"), "{error}");
    assert!(
        !dir.join(installer_name("2.2.0")).exists(),
        "the bad installer is deleted"
    );
}

#[test]
fn an_unreadable_checksum_stops_before_anything_is_downloaded() {
    let dir = scratch("no-checksum");
    let download = FakeDownload {
        checksum: Ok("nothing useful".to_string()),
        installer: Ok(b"hello".to_vec()),
    };
    assert!(download_offer(&download, &offer("2.2.0"), &dir).is_err());
    assert!(!dir.join(installer_name("2.2.0")).exists());
}

fn installed_window() -> App {
    let mut app = App::new(None, String::new(), Settings::default());
    app.update.mode = UpdateMode::Installed;
    app
}

#[test]
fn a_development_run_never_checks_for_updates() {
    let mut app = App::new(None, String::new(), Settings::default());
    assert_eq!(
        app.update.mode,
        UpdateMode::Dev,
        "tests run from a target folder"
    );
    let _ = update(&mut app, Msg::CheckUpdates);
    assert_eq!(app.update.status, UpdateStatus::Idle);
}

#[test]
fn restarting_asks_first_and_only_a_ready_installed_update_can_be_restarted_into() {
    let mut app = installed_window();
    let _ = update(&mut app, Msg::AskRestartUpdate);
    assert!(
        !app.update_confirm,
        "nothing is ready, so there is nothing to ask about"
    );

    app.update.status = UpdateStatus::Ready;
    app.update.version = Some("2.2.0".to_string());
    let _ = update(&mut app, Msg::AskRestartUpdate);
    assert!(app.update_confirm, "a ready update asks first");

    let _ = update(&mut app, Msg::CancelRestartUpdate);
    assert!(
        !app.update_confirm,
        "cancel is a no-op that closes the question"
    );
    assert_eq!(app.update.status, UpdateStatus::Ready);
}

#[test]
fn restarting_into_an_update_asks_about_unsaved_files_and_cancel_keeps_update_ready() {
    let mut app = installed_window();
    let mut document =
        dawsha_desktop::app::files::editor::EditorDocument::from_bytes(b"original", "src/draft.rs")
            .expect("test document loads");
    document
        .editor
        .insert_text("changed")
        .expect("test edit applies");
    app.files.editors.insert(document.path.clone(), document);
    app.update.status = UpdateStatus::Ready;
    app.update_file = Some(std::env::temp_dir().join("installer-not-started.exe"));
    let _ = update(&mut app, Msg::AskRestartUpdate);

    let _ = update(&mut app, Msg::ConfirmRestartUpdate);

    assert_eq!(app.confirm_quit, Some(vec!["src/draft.rs".into()]));
    assert_eq!(app.update.status, UpdateStatus::Ready);
    assert!(!app.update_confirm);
    let _ = update(&mut app, Msg::CancelQuit);
    assert!(app.confirm_quit.is_none());
    assert_eq!(app.update.status, UpdateStatus::Ready);
}

#[test]
fn the_update_offer_opens_download_actions_and_starts_only_after_selection() {
    let mut app = installed_window();
    app.update.status = UpdateStatus::Available;
    app.update.version = Some("99.0.0".into());
    app.update_offer = Some(Offer {
        version: "99.0.0".into(),
        asset: "Dawsha-Setup-99.0.0.exe".into(),
        installer_url: format!("{DOWNLOAD_HOST}installer"),
        checksum_url: format!("{DOWNLOAD_HOST}checksum"),
        notes: String::new(),
        released: None,
    });

    let _ = update(&mut app, Msg::ShowUpdateOffer);
    assert!(app.update_offer_open);
    let _ = update(&mut app, Msg::DownloadUpdate);
    assert!(!app.update_offer_open);
    assert_eq!(app.update.status, UpdateStatus::Downloading);
}

#[test]
fn stable_skips_previews_preview_takes_the_newest_of_both_and_going_back_is_older_stable() {
    let mut flagged = native_release("2.12.0");
    flagged["prerelease"] = json!(true);
    let releases = json!([
        native_release("2.9.0"),
        native_release("2.10.0-preview.2"),
        native_release("2.10.0-preview.10"),
        flagged,
    ]);
    assert!(select_release(&releases, "2.9.0").is_none());
    let preview = select_from(&releases, "2.10.0-preview.2", Channel::Preview).expect("newer");
    assert_eq!(preview.version, "2.12.0");
    let older = select_back(&releases, "2.10.0-preview.10").expect("an older stable");
    assert_eq!(older.version, "2.9.0");
    let earlier_app = json!([native_release("1.16.6")]);
    assert!(
        select_back(&earlier_app, "2.10.0-preview.10").is_none(),
        "the earlier Dawsha's installer is never run"
    );
    assert!(dawsha_desktop::update_check::is_newer(
        "2.10.0",
        "2.10.0-preview.10"
    ));
}

#[test]
fn only_this_projects_releases_and_githubs_download_hosts_are_followed() {
    assert!(allowed_download_url(&format!(
        "{DOWNLOAD_HOST}v1.0.0/a.exe"
    )));
    assert!(allowed_download_url(
        "https://objects.githubusercontent.com/a"
    ));
    for url in [
        "http://objects.githubusercontent.com/a",
        "https://github.com/someone/else/releases/download/v1/a.exe",
        "https://objects.githubusercontent.com.example.com/a",
    ] {
        assert!(!allowed_download_url(url), "{url}");
    }
}

#[test]
fn an_older_version_is_not_downloaded_unless_the_person_asked_to_go_back() {
    let mut app = installed_window();
    app.update.current_version = "2.10.0".into();
    app.update_offer = Some(offer("2.9.0"));
    let _ = update(&mut app, Msg::DownloadUpdate);
    assert_eq!(app.update.status, UpdateStatus::Error);
}
