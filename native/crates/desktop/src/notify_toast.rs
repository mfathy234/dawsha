//! The Windows toast for a session that needs the user. A click is kept until the window takes it, as a session id.

use dawsha_system::NotificationText;
use std::sync::Mutex;

/// The app id the toasts are sent under; it is the native preview's own, not the Electron app's.
#[cfg(windows)]
const APP_ID: &str = "io.github.mfathy234.dawsha.native";

/// What the user did with a notification, including an optional approval answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Activation {
    /// The session whose notification was activated.
    pub session: u64,
    /// The user's choice, when the toast had approval buttons.
    pub answer: Option<bool>,
    /// The exact terminal text shown when the buttons were created.
    pub prompt: Option<String>,
}

static ACTIVATIONS: Mutex<Vec<Activation>> = Mutex::new(Vec::new());

/// The actions activated since the last call, oldest first.
pub fn take_activations() -> Vec<Activation> {
    ACTIVATIONS
        .lock()
        .map(|mut items| std::mem::take(&mut *items))
        .unwrap_or_default()
}

/// Shows the toast. Clicking it records `session` for the window to focus. A silent toast has no sound.
#[cfg(windows)]
pub fn show(
    text: &NotificationText,
    silent: bool,
    session: u64,
    prompt: Option<String>,
) -> Result<(), String> {
    use tauri_winrt_notification::{Sound, Toast};
    let mut toast = Toast::new(APP_ID)
        .title(&text.title)
        .text1(&text.body)
        .text2(&text.attribution)
        .sound((!silent).then_some(Sound::Default));
    if prompt.is_some() {
        toast = toast
            .add_button("Allow", "allow")
            .add_button("Deny", "deny");
    }
    toast
        .on_activated(move |action| {
            let answer = match action.as_deref() {
                Some("allow") => Some(true),
                Some("deny") => Some(false),
                _ => None,
            };
            if let Ok(mut activations) = ACTIVATIONS.lock() {
                activations.push(Activation {
                    session,
                    answer,
                    prompt: prompt.clone(),
                });
            }
            Ok(())
        })
        .show()
        .map_err(|_| "The notification could not be shown.".to_string())
}

/// Toasts are a Windows feature; elsewhere nothing is shown.
#[cfg(not(windows))]
pub fn show(
    _text: &NotificationText,
    _silent: bool,
    _session: u64,
    _prompt: Option<String>,
) -> Result<(), String> {
    Ok(())
}
