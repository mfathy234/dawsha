use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::settings::Settings;
use dawsha_desktop::update_check::{
    download_offer, installer_name, is_newer, parse_checksum, select_release, sha256_file,
    Download, Offer,
};
use dawsha_desktop::updates::{UpdateMode, UpdateStatus};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
const HELLO_SHA256: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
const DOWNLOAD_HOST: &str = "https://github.com/mfathy234/dawsha/releases/download/";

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
        "tag_name": format!("native-v{version}"),
        "assets": [
            asset(&installer, DOWNLOAD_HOST),
            asset(&format!("{installer}.sha256"), DOWNLOAD_HOST),
        ],
    })
}

fn release_list() -> Value {
    let mut without_checksum = native_release("0.3.0");
    without_checksum["assets"] = json!([asset(&installer_name("0.3.0"), DOWNLOAD_HOST)]);
    let mut foreign_host = native_release("0.4.0");
    foreign_host["assets"][0]["browser_download_url"] =
        json!("https://example.com/Dawsha-Native-Preview-Setup-0.4.0.exe");
    json!([
        {"tag_name": "desktop-v9.9.9", "assets": []},
        {"tag_name": "v2.0.0", "assets": []},
        native_release("0.1.0"),
        native_release("0.9.0"),
        native_release("0.10.0"),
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
        installer_url: format!(
            "{DOWNLOAD_HOST}native-v{version}/{}",
            installer_name(version)
        ),
        checksum_url: format!(
            "{DOWNLOAD_HOST}native-v{version}/{}.sha256",
            installer_name(version)
        ),
        notes: String::new(),
        released: None,
    }
}

#[test]
fn only_native_tags_newer_than_this_build_are_offered() {
    let picked = select_release(&release_list(), "0.1.0").expect("a newer native build");
    assert_eq!(
        picked.version, "0.10.0",
        "versions compare by number, not text"
    );
    assert_eq!(picked.asset, "Dawsha-Native-Preview-Setup-0.10.0.exe");
    assert!(picked.installer_url.starts_with(DOWNLOAD_HOST));
    assert!(picked.checksum_url.ends_with(".exe.sha256"));
}

#[test]
fn nothing_is_offered_when_this_build_is_the_newest_or_the_list_is_empty() {
    assert!(select_release(&release_list(), "0.10.0").is_none());
    assert!(select_release(&json!([]), "0.1.0").is_none());
    assert!(select_release(&json!({"message": "rate limited"}), "0.1.0").is_none());
}

#[test]
fn a_release_without_its_checksum_or_from_another_host_is_skipped() {
    let only_broken = json!([
        {"tag_name": "native-v0.3.0", "assets": [asset(&installer_name("0.3.0"), DOWNLOAD_HOST)]},
        {"tag_name": "native-v0.4.0", "assets": [
            asset(&installer_name("0.4.0"), "https://example.com/"),
            asset(&format!("{}.sha256", installer_name("0.4.0")), "https://example.com/")
        ]},
    ]);
    assert!(select_release(&only_broken, "0.1.0").is_none());
}

#[test]
fn versions_compare_by_their_numbers() {
    assert!(is_newer("0.10.0", "0.9.9"));
    assert!(!is_newer("0.1", "0.1.0"), "missing parts count as zero");
    assert!(!is_newer("0.1.0", "0.1.0"));
    assert!(
        !is_newer("0.2.0-beta", "0.1.0"),
        "a version that does not parse is never offered"
    );
}

#[test]
fn the_checksum_is_read_from_a_named_or_bare_line() {
    let named = format!("{HELLO_SHA256}  Dawsha-Native-Preview-Setup-0.2.0.exe\n");
    assert_eq!(
        parse_checksum(&named, "Dawsha-Native-Preview-Setup-0.2.0.exe"),
        Some(HELLO_SHA256.to_string())
    );
    assert_eq!(
        parse_checksum(
            &HELLO_SHA256.to_ascii_uppercase(),
            "Dawsha-Native-Preview-Setup-0.2.0.exe"
        ),
        Some(HELLO_SHA256.to_string()),
        "the digest is compared in lower case"
    );
    assert_eq!(
        parse_checksum(HELLO_SHA256, "Dawsha-Native-Preview-Setup-0.2.0.exe"),
        Some(HELLO_SHA256.to_string())
    );
}

#[test]
fn a_checksum_for_another_file_or_a_broken_one_is_refused() {
    let other = format!("{HELLO_SHA256}  Dawsha-Native-Preview-Setup-0.1.0.exe");
    assert!(parse_checksum(&other, "Dawsha-Native-Preview-Setup-0.2.0.exe").is_none());
    assert!(parse_checksum("not a digest", "Dawsha-Native-Preview-Setup-0.2.0.exe").is_none());
    assert!(parse_checksum("", "Dawsha-Native-Preview-Setup-0.2.0.exe").is_none());
}

#[test]
fn sha256_of_a_file_matches_the_known_digest_including_an_empty_file() {
    let dir = scratch("sha256");
    let hello = dir.join("hello.bin");
    fs::write(&hello, b"hello").expect("write");
    assert_eq!(sha256_file(&hello).expect("hash"), HELLO_SHA256);
    let empty = dir.join("empty.bin");
    fs::write(&empty, b"").expect("write");
    assert_eq!(sha256_file(&empty).expect("hash"), EMPTY_SHA256);
}

#[test]
fn a_matching_installer_is_kept_in_the_updates_folder_even_with_an_arabic_name() {
    let dir = scratch("keep").join("تحديثات");
    let download = FakeDownload {
        checksum: Ok(format!("{HELLO_SHA256}  {}", installer_name("0.2.0"))),
        installer: Ok(b"hello".to_vec()),
    };
    let path = download_offer(&download, &offer("0.2.0"), &dir).expect("the download checks out");
    assert_eq!(path, dir.join(installer_name("0.2.0")));
    assert_eq!(fs::read(&path).expect("kept"), b"hello");
}

#[test]
fn a_bad_hash_deletes_the_installer_and_says_so_plainly() {
    let dir = scratch("bad-hash");
    let download = FakeDownload {
        checksum: Ok(format!("{EMPTY_SHA256}  {}", installer_name("0.2.0"))),
        installer: Ok(b"hello".to_vec()),
    };
    let error =
        download_offer(&download, &offer("0.2.0"), &dir).expect_err("the hash does not match");
    assert!(error.contains("checksum"), "{error}");
    assert!(
        !dir.join(installer_name("0.2.0")).exists(),
        "the bad installer is deleted"
    );
}

#[test]
fn a_failed_download_deletes_the_partial_installer() {
    let dir = scratch("failed-download");
    let download = FakeDownload {
        checksum: Ok(format!("{HELLO_SHA256}  {}", installer_name("0.2.0"))),
        installer: Err("The update could not be downloaded.".to_string()),
    };
    let error = download_offer(&download, &offer("0.2.0"), &dir).expect_err("the download failed");
    assert_eq!(error, "The update could not be downloaded.");
    assert!(!dir.join(installer_name("0.2.0")).exists());
}

#[test]
fn an_unreadable_checksum_stops_before_anything_is_downloaded() {
    let dir = scratch("no-checksum");
    let download = FakeDownload {
        checksum: Ok("nothing useful".to_string()),
        installer: Ok(b"hello".to_vec()),
    };
    assert!(download_offer(&download, &offer("0.2.0"), &dir).is_err());
    assert!(!dir.join(installer_name("0.2.0")).exists());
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
    app.update.version = Some("0.2.0".to_string());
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
fn confirming_without_a_question_or_without_a_ready_update_does_nothing() {
    let mut app = installed_window();
    app.update.status = UpdateStatus::Idle;
    let _ = update(&mut app, Msg::ConfirmRestartUpdate);
    assert_eq!(app.update.status, UpdateStatus::Idle);

    app.update_confirm = true;
    let _ = update(&mut app, Msg::ConfirmRestartUpdate);
    assert!(!app.update_confirm, "the question is closed");
    assert_eq!(
        app.update.status,
        UpdateStatus::Idle,
        "nothing is installed"
    );
    assert!(app.update_file.is_none());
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
fn an_automatic_check_that_fails_stays_quiet_and_a_manual_one_reports_it() {
    let mut app = installed_window();
    let _ = update(
        &mut app,
        Msg::UpdateChecked {
            manual: false,
            result: Err("Couldn't reach GitHub. Check your connection and try again.".into()),
        },
    );
    assert_eq!(app.update.status, UpdateStatus::Idle);
    assert!(app.update.error.is_none());

    let _ = update(
        &mut app,
        Msg::UpdateChecked {
            manual: true,
            result: Err("Couldn't reach GitHub. Check your connection and try again.".into()),
        },
    );
    assert_eq!(app.update.status, UpdateStatus::Error);
    assert!(app
        .update
        .error
        .as_deref()
        .is_some_and(|e| e.contains("GitHub")));
}

#[test]
fn a_failed_download_shows_the_error_and_the_next_check_is_scheduled() {
    let mut app = installed_window();
    let _ = update(
        &mut app,
        Msg::UpdateDownloaded(Err("The update could not be downloaded.".into())),
    );
    assert_eq!(app.update.status, UpdateStatus::Error);
    assert!(
        app.update.checked_at.is_some(),
        "the failed attempt is timed"
    );
    assert!(app.update_file.is_none());
}

#[test]
fn portable_builds_show_found_updates_without_downloading_and_can_dismiss_them() {
    let mut app = installed_window();
    app.update.mode = UpdateMode::Portable;
    let _ = update(
        &mut app,
        Msg::UpdateChecked {
            manual: true,
            result: Ok(Some(Offer {
                version: "0.3.0".into(),
                asset: "Dawsha-Native-Preview-Setup-0.3.0.exe".into(),
                installer_url: format!("{DOWNLOAD_HOST}installer"),
                checksum_url: format!("{DOWNLOAD_HOST}checksum"),
                notes: String::new(),
                released: None,
            })),
        },
    );
    assert_eq!(app.update.status, UpdateStatus::Available);
    assert_eq!(app.update.version.as_deref(), Some("0.3.0"));
    assert!(dawsha_desktop::updates::show_pill(&app.update));

    let _ = update(&mut app, Msg::DismissUpdate);
    assert!(!dawsha_desktop::updates::show_pill(&app.update));
}

#[test]
fn retry_after_a_download_error_reuses_the_found_release() {
    let mut app = installed_window();
    let offer = Offer {
        version: "0.3.0".into(),
        asset: "Dawsha-Native-Preview-Setup-0.3.0.exe".into(),
        installer_url: format!("{DOWNLOAD_HOST}installer"),
        checksum_url: format!("{DOWNLOAD_HOST}checksum"),
        notes: String::new(),
        released: None,
    };
    app.update_offer = Some(offer.clone());
    app.update.version = Some(offer.version);
    app.update.status = UpdateStatus::Error;
    let next_check = app.update_check_at;

    let _ = update(&mut app, Msg::UpdatePressed);
    assert_eq!(app.update.status, UpdateStatus::Downloading);
    assert_eq!(
        app.update_check_at, next_check,
        "retry does not restart the release check"
    );
}

#[test]
fn the_update_offer_opens_download_actions_and_starts_only_after_selection() {
    let mut app = installed_window();
    app.update.status = UpdateStatus::Available;
    app.update.version = Some("0.3.0".into());
    app.update_offer = Some(Offer {
        version: "0.3.0".into(),
        asset: "Dawsha-Native-Preview-Setup-0.3.0.exe".into(),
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
fn opening_one_update_dialog_closes_the_other() {
    let mut app = installed_window();
    app.update.status = UpdateStatus::Ready;
    app.update.version = Some("0.3.0".into());
    app.update_file = Some(std::env::temp_dir().join("dawsha-update-installer.exe"));

    let _ = update(&mut app, Msg::ShowUpdateOffer);
    assert!(app.update_offer_open);
    let _ = update(&mut app, Msg::UpdatePressed);

    assert!(app.update_confirm);
    assert!(!app.update_offer_open);
    let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
}
