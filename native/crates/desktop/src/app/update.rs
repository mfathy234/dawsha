//! The window's update check: looking for a newer native preview, downloading and checking its installer, and restarting
//! into it once the user agrees. Network work runs off the window's thread and comes back as messages.

use super::{App, Msg};
use crate::http::UreqSend;
use crate::services::now_millis;
#[cfg(not(target_os = "macos"))]
use crate::startup::is_supported;
use crate::update_check::{
    download_offer, find_offer, is_newer, is_prerelease, Channel, Found, Offer, UreqDownload,
    UPDATES_DIR,
};
#[cfg(not(target_os = "macos"))]
use crate::updates::detect_mode;
use crate::updates::{UpdateMode, UpdateState, UpdateStatus};
use dawsha_supervisor::paths::data_dir;
use iced::Task;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long after the window starts its first update check waits.
pub const FIRST_CHECK_AFTER: Duration = Duration::from_secs(10);
/// How long between the automatic update checks.
pub const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

/// The update state a window starts with: installed builds check for updates, development runs do not.
pub fn initial_state() -> UpdateState {
    #[cfg(not(target_os = "macos"))]
    let mode = {
        let installed = std::env::current_exe().is_ok_and(|exe| is_supported(cfg!(windows), &exe));
        let portable =
            dawsha_core::portable::root().map(|root| root.to_string_lossy().into_owned());
        detect_mode(installed, portable.as_deref(), false)
    };
    #[cfg(target_os = "macos")]
    let mode = std::env::current_exe().map_or(UpdateMode::Dev, |exe| {
        crate::updates::mac_mode(&exe, crate::mac_install::bundle_writable(&exe))
    });
    UpdateState::new(env!("CARGO_PKG_VERSION"), mode)
}

/// Where downloaded installers wait: the updates folder inside the native data folder.
pub fn installer_dir() -> PathBuf {
    data_dir().join(UPDATES_DIR)
}

/// Whether the window should start an automatic check now: not for development runs, not while one is running.
pub fn check_due(app: &App, now: Instant) -> bool {
    app.update.mode != UpdateMode::Dev
        && app.settings.auto_update_check
        && !is_busy(&app.update)
        && app.update_check_at.is_some_and(|at| now >= at)
}

/// Opens the release notes once after an installed build moved to a newer version; a first run only notes it.
fn offer_notes(app: &mut App) {
    let current = app.update.current_version.clone();
    if app.update.mode == UpdateMode::Dev
        || app.settings.last_seen_version.as_deref() == Some(current.as_str())
    {
        return;
    }
    let seen = app.settings.last_seen_version.clone();
    if let Some(seen) = seen.filter(|seen| is_newer(&current, seen)) {
        if !super::lantern_offer::open(app, &seen) {
            app.whats_new = Some(false);
        }
        app.whats_new_from = Some(seen);
    }
    super::change_settings(app, |s| s.last_seen_version = Some(current));
}

/// Starts the automatic check when one is due. Called on every tick.
pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    offer_notes(app);
    if check_due(app, now) {
        return check(app, false);
    }
    Task::none()
}

/// Looks for a newer release. A manual check reports its failures; an automatic one stays quiet about them.
pub(super) fn check(app: &mut App, manual: bool) -> Task<Msg> {
    // A downloaded "go back" waits for its restart; a check would forget it.
    let going_back = app.update_going_back && app.update.status == UpdateStatus::Ready;
    if app.update.mode == UpdateMode::Dev || is_busy(&app.update) || going_back {
        return Task::none();
    }
    app.update_check_at = None;
    app.update.status = UpdateStatus::Checking;
    app.update.error = None;
    app.update.dismissed = false;
    let current = app.update.current_version.clone();
    let channel = app.settings.update_channel;
    crate::work::perform(
        async move { find_offer(&UreqSend, &current, channel) },
        move |result| Msg::UpdateChecked { manual, result },
    )
}

/// The check finished: nothing newer, a release to download, or why the check failed.
pub(super) fn checked(app: &mut App, manual: bool, result: Result<Found, String>) -> Task<Msg> {
    app.update.checked_at = Some(now_ms());
    schedule_next(app);
    let found = match result {
        Ok(found) => found,
        Err(error) => {
            if manual {
                fail(app, error);
            } else {
                app.update.status = UpdateStatus::Idle;
            }
            return Task::none();
        }
    };
    // An answer asked for before the channel changed may still arrive.
    let stable = app.settings.update_channel == Channel::Stable;
    app.update_back = found.back.filter(|_| stable);
    app.update_going_back = false;
    match found
        .newer
        .filter(|offer| !(stable && is_prerelease(&offer.version)))
    {
        Some(offer) => {
            app.update.status = UpdateStatus::Available;
            app.update.version = Some(offer.version.clone());
            app.update_offer = Some(offer);
        }
        None => {
            app.update.status = UpdateStatus::Idle;
            app.update.version = None;
            app.update_offer = None;
        }
    }
    Task::none()
}

/// Changing the channel forgets what the other one found, so nothing from it is installed. Going back
/// to Stable never downgrades by itself.
pub(super) fn set_channel(app: &mut App, channel: Channel) -> Task<Msg> {
    if app.settings.update_channel == channel {
        return Task::none();
    }
    super::change_settings(app, |s| s.update_channel = channel);
    app.update.status = UpdateStatus::Idle;
    app.update.version = None;
    app.update.error = None;
    app.update_offer = None;
    app.update_back = None;
    app.update_file = None;
    app.update_offer_open = false;
    app.update_confirm = false;
    app.update_back_confirm = false;
    app.update_going_back = false;
    check(app, false)
}

/// Asks before going back to an older stable version; only an installed build installs one.
pub(super) fn ask_go_back(app: &mut App) {
    if app.update.mode == UpdateMode::Installed && app.update_back.is_some() {
        app.update_back_confirm = true;
    }
}

pub(super) fn cancel_go_back(app: &mut App) {
    app.update_back_confirm = false;
}

/// The person's own "go back": the one way an older version is downloaded.
pub(super) fn confirm_go_back(app: &mut App) -> Task<Msg> {
    if !std::mem::take(&mut app.update_back_confirm) {
        return Task::none();
    }
    let Some(offer) = app.update_back.clone() else {
        return Task::none();
    };
    app.update_going_back = true;
    app.update.version = Some(offer.version.clone());
    app.update_offer = Some(offer.clone());
    download_offer_task(app, offer)
}

/// The installer download finished: it is ready to install once its checksum matched, or it failed.
pub(super) fn downloaded(app: &mut App, result: Result<PathBuf, String>) {
    // A download started before the channel changed is not the one on offer.
    let stale = result.as_ref().is_ok_and(|path| {
        app.update_offer
            .as_ref()
            .is_none_or(|offer| !path.ends_with(&offer.asset))
    });
    if stale {
        return;
    }
    match result {
        Ok(path) => {
            app.update.status = UpdateStatus::Ready;
            app.update.percent = 100.0;
            app.update.error = None;
            app.update_file = Some(path);
        }
        Err(error) => fail(app, error),
    }
}

/// The update pill was pressed: ready updates ask first, failed ones are checked again.
pub(super) fn pill_pressed(app: &mut App) -> Task<Msg> {
    match app.update.status {
        UpdateStatus::Ready => {
            ask_restart(app);
            Task::none()
        }
        UpdateStatus::Error => retry(app),
        UpdateStatus::Available if app.update.mode == UpdateMode::Installed => download(app),
        UpdateStatus::Available => {
            let version = app.update.version.as_deref().unwrap_or("");
            Task::done(Msg::OpenExternal(release_page(version)))
        }
        _ => Task::none(),
    }
}

fn release_page(version: &str) -> String {
    format!("https://github.com/mfathy234/dawsha/releases/tag/v{version}")
}

/// Retries the failed stage: only the download when the release was already found.
pub(super) fn retry(app: &mut App) -> Task<Msg> {
    if let Some(offer) = app.update_offer.clone() {
        download_offer_task(app, offer)
    } else {
        check(app, true)
    }
}

pub(super) fn download(app: &mut App) -> Task<Msg> {
    let Some(offer) = app.update_offer.clone() else {
        return check(app, true);
    };
    download_offer_task(app, offer)
}

fn download_offer_task(app: &mut App, offer: Offer) -> Task<Msg> {
    if app.update.mode == UpdateMode::Portable {
        return Task::done(Msg::OpenExternal(release_page(&offer.version)));
    }
    if !app.update_going_back && !is_newer(&offer.version, &app.update.current_version) {
        fail(
            app,
            format!(
                "{} is not newer than {}, so it was not downloaded.",
                offer.version, app.update.current_version
            ),
        );
        return Task::none();
    }
    app.update.status = UpdateStatus::Downloading;
    app.update.percent = 0.0;
    app.update.error = None;
    app.update.dismissed = false;
    let installer_dir = installer_dir();
    crate::work::perform(
        async move { download_offer(&UreqDownload, &offer, &installer_dir) },
        Msg::UpdateDownloaded,
    )
}

/// Hides an available, failed or ready update until the user checks again.
pub(super) fn dismiss(app: &mut App) {
    if !matches!(
        app.update.status,
        UpdateStatus::Available | UpdateStatus::Error | UpdateStatus::Ready
    ) {
        return;
    }
    app.update.dismissed = true;
    app.update_confirm = false;
    app.update_offer_open = false;
}

/// Opens the question about restarting into the ready update. Nothing happens unless an installed build has one ready.
pub(super) fn ask_restart(app: &mut App) {
    if can_restart(app) {
        app.update_offer_open = false;
        app.update_confirm = true;
    }
}

pub(super) fn cancel_restart(app: &mut App) {
    app.update_confirm = false;
}

/// Starts the installer and quits the window. The installer stops the supervisor, so the sessions end;
/// the saved panes are opened again afterwards.
pub(super) fn confirm_restart(app: &mut App) -> Task<Msg> {
    if !app.update_confirm {
        return Task::none();
    }
    app.update_confirm = false;
    if !can_restart(app) {
        return Task::none();
    }
    let Some(installer) = app.update_file.clone() else {
        return Task::none();
    };
    if super::leaving::must_ask(app) {
        app.restart_after_quit = true;
        return super::windows::show_main(app.main_window);
    }
    start_ready_update(app, &installer)
}

/// Starts a ready installer after the unsaved-file question has been resolved.
pub(super) fn install_ready_update(app: &mut App) -> Task<Msg> {
    if !can_restart(app) {
        return Task::none();
    }
    let Some(installer) = app.update_file.clone() else {
        return Task::none();
    };
    start_ready_update(app, &installer)
}

fn start_ready_update(app: &mut App, installer: &Path) -> Task<Msg> {
    match start_installer(installer, app.update.version.as_deref().unwrap_or(""), true) {
        Ok(()) => {
            app.services.runtime.stop_container_log();
            super::restore::flush(app);
            super::day::close(app);
            super::missions::close_engine(app);
            if let Some(link) = app.link.as_ref() {
                link.flush();
            }
            iced::exit()
        }
        Err(error) => {
            fail(app, error);
            Task::none()
        }
    }
}

/// A downloaded update is installed when Dawsha quits, without opening it again.
pub(super) fn install_on_quit(app: &App) -> Result<(), String> {
    if !can_restart(app) {
        return Ok(());
    }
    if let Some(installer) = app.update_file.as_deref() {
        #[cfg(target_os = "macos")]
        return start_installer(
            installer,
            app.update.version.as_deref().unwrap_or(""),
            false,
        );
        #[cfg(not(target_os = "macos"))]
        // The window is closing, so there is nowhere left to show a failure; the next start offers it again.
        let _ = start_installer(
            installer,
            app.update.version.as_deref().unwrap_or(""),
            false,
        );
    }
    Ok(())
}

/// Whether quitting now would install a downloaded update.
pub(super) fn installs_on_quit(app: &App) -> bool {
    can_restart(app) && app.update_file.is_some()
}

/// Runs the installer silently. The window does not wait for it: the installer runs on its own.
/// `/FROMAPP` tells it the person was already asked about the running sessions.
fn start_installer(installer: &Path, _version: &str, reopen: bool) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return crate::mac_install::start(installer, _version, reopen);
    #[cfg(not(target_os = "macos"))]
    std::process::Command::new(installer)
        .args(["/S", "/FROMAPP"])
        .args((!reopen).then_some("/NORUN"))
        .spawn()
        .map(|_| ())
        .map_err(|_| "The update could not be started. Try again later.".to_string())
}

fn can_restart(app: &App) -> bool {
    app.update.status == UpdateStatus::Ready && app.update.mode == UpdateMode::Installed
}

fn is_busy(state: &UpdateState) -> bool {
    matches!(
        state.status,
        UpdateStatus::Checking | UpdateStatus::Downloading
    )
}

fn fail(app: &mut App, error: String) {
    app.update.status = UpdateStatus::Error;
    app.update.error = Some(error);
    app.update.checked_at = Some(now_ms());
}

fn schedule_next(app: &mut App) {
    app.update_check_at = Some(Instant::now() + CHECK_EVERY);
}

/// The first automatic check's time, measured from when the window started.
pub fn first_check_at(started: Instant) -> Instant {
    started + FIRST_CHECK_AFTER
}

/// Unix milliseconds for the update state's timestamps.
pub fn now_ms() -> u64 {
    u64::try_from(now_millis()).unwrap_or(0)
}
