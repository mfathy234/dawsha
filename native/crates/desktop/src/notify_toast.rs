//! The Windows toast for a session that needs the user. A click is kept until the window takes it, as a session id.

use dawsha_system::NotificationText;
use std::sync::Mutex;

/// The app id the toasts are sent under; it is the native preview's own, not the Electron app's.
#[cfg(windows)]
const APP_ID: &str = "io.github.mfathy234.dawsha.native";

static CLICKS: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// The sessions whose toasts were clicked since the last call, oldest first.
pub fn take_clicks() -> Vec<u64> {
    CLICKS
        .lock()
        .map(|mut clicks| std::mem::take(&mut *clicks))
        .unwrap_or_default()
}

/// Shows the toast. Clicking it records `session` for the window to focus. A silent toast has no sound.
#[cfg(windows)]
pub fn show(text: &NotificationText, silent: bool, session: u64) -> Result<(), String> {
    use tauri_winrt_notification::{Sound, Toast};
    Toast::new(APP_ID)
        .title(&text.title)
        .text1(&text.body)
        .text2(&text.attribution)
        .sound((!silent).then_some(Sound::Default))
        .on_activated(move |_| {
            if let Ok(mut clicks) = CLICKS.lock() {
                clicks.push(session);
            }
            Ok(())
        })
        .show()
        .map_err(|_| "The notification could not be shown.".to_string())
}

/// Toasts are a Windows feature; elsewhere nothing is shown.
#[cfg(not(windows))]
pub fn show(_text: &NotificationText, _silent: bool, _session: u64) -> Result<(), String> {
    Ok(())
}
