//! The Windows toast or macOS notification for a session that needs the user. A click is kept until the window takes it, as a session id.

use dawsha_system::NotificationText;
use std::sync::Mutex;

/// The app id the toasts are sent under; it is the native preview's own, not Dawsha 1's.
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

/// Shows the notification. Clicking it records `session` for the window to focus. A silent one has no sound.
#[cfg(target_os = "macos")]
pub fn show(
    text: &NotificationText,
    silent: bool,
    session: u64,
    prompt: Option<String>,
) -> Result<(), String> {
    use dawsha_winsafe::macos_notice::{self, Notice};
    static FAILURE: Mutex<Option<String>> = Mutex::new(None);
    let notice = Notice {
        id: next_id(),
        title: text.title.clone(),
        subtitle: text.attribution.clone(),
        body: text.body.clone(),
        silent,
        answerable: prompt.is_some() && banner_shows_whole(&text.body),
    };
    if let Ok(mut shown) = SHOWN.lock() {
        remember(&mut shown, notice.id.clone(), session, prompt);
    }
    let result = macos_notice::show(notice, chosen);
    match FAILURE.lock() {
        Ok(mut last) => told_once(&mut last, result),
        Err(_) => result,
    }
}

/// Whether a macOS banner shows all of `body` before it is opened, which is about two lines. Only then may it offer
/// Allow; otherwise a click opens the session. Other alphabets and invisible characters could hide a part.
#[cfg(target_os = "macos")]
fn banner_shows_whole(body: &str) -> bool {
    body.len() <= 50 && body.bytes().all(|byte| matches!(byte, b' '..=b'~'))
}

/// How many notifications a click is still understood for.
#[cfg(target_os = "macos")]
const SHOWN_MAX: usize = 200;

/// The id, session and approval prompt of the latest notifications, oldest first. The prompt stays here: what macOS is
/// given, it keeps on disk.
#[cfg(target_os = "macos")]
type Shown = std::collections::VecDeque<(String, u64, Option<String>)>;
#[cfg(target_os = "macos")]
static SHOWN: Mutex<Shown> = Mutex::new(Shown::new());

/// Never the id of an earlier run, whose notifications macOS may still list: its session numbers can mean others now.
#[cfg(target_os = "macos")]
fn next_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let now = crate::services::now_millis();
    format!("{}-{now}-{number}", std::process::id())
}

#[cfg(target_os = "macos")]
fn remember(shown: &mut Shown, id: String, session: u64, prompt: Option<String>) {
    if shown.len() >= SHOWN_MAX {
        shown.pop_front();
    }
    shown.push_back((id, session, prompt));
}

/// What a click on the notification `id` asks for; None for one this run does not know.
#[cfg(target_os = "macos")]
fn activation(shown: &mut Shown, id: &str, answer: Option<bool>) -> Option<Activation> {
    let at = shown.iter().position(|(known, ..)| known == id)?;
    let (_, session, prompt) = shown.remove(at)?;
    Some(Activation {
        session,
        answer,
        prompt,
    })
}

#[cfg(target_os = "macos")]
fn chosen(id: &str, answer: Option<bool>) {
    let found = SHOWN
        .lock()
        .ok()
        .and_then(|mut shown| activation(&mut shown, id, answer));
    if let (Some(found), Ok(mut activations)) = (found, ACTIVATIONS.lock()) {
        activations.push(found);
    }
}

/// Says a failure once and not again for every notification, until one is shown.
#[cfg(target_os = "macos")]
fn told_once(last: &mut Option<String>, result: Result<(), String>) -> Result<(), String> {
    let again = result.is_err() && result.as_ref().err() == last.as_ref();
    *last = result.as_ref().err().cloned();
    if again {
        Ok(())
    } else {
        result
    }
}

/// On other systems nothing is shown.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn show(
    _text: &NotificationText,
    _silent: bool,
    _session: u64,
    _prompt: Option<String>,
) -> Result<(), String> {
    Ok(())
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn a_click_finds_its_session_and_an_unknown_one_finds_none() {
        let mut shown = Shown::new();
        remember(&mut shown, "a".into(), 7, Some("Run it?".into()));
        remember(&mut shown, "b".into(), 8, None);
        assert_eq!(activation(&mut shown, "of-an-earlier-run", None), None);
        let expected = Activation {
            session: 7,
            answer: Some(true),
            prompt: Some("Run it?".into()),
        };
        assert_eq!(activation(&mut shown, "a", Some(true)), Some(expected));
        assert_eq!(activation(&mut shown, "a", Some(true)), None);
    }

    #[test]
    fn allow_is_offered_only_for_text_the_banner_shows_whole() {
        assert!(banner_shows_whole("Wants to run npm run build"));
        assert!(!banner_shows_whole(&format!(
            "Wants to run {}",
            "a".repeat(38)
        )));
        assert!(!banner_shows_whole("Wants to run a\nrm -rf b"));
        assert!(!banner_shows_whole("Wants to run a\u{202e}b"));
    }

    #[test]
    fn only_the_latest_notifications_are_kept() {
        let mut shown = Shown::new();
        for number in 0..SHOWN_MAX + 5 {
            remember(&mut shown, number.to_string(), 1, None);
        }
        assert_eq!(shown.len(), SHOWN_MAX);
        assert_eq!(activation(&mut shown, "4", None), None);
        assert!(activation(&mut shown, "5", None).is_some());
    }

    #[test]
    fn a_failure_is_said_once_until_a_notification_is_shown() {
        let mut last = None;
        let failed = || Err("Off.".to_string());
        assert!(told_once(&mut last, failed()).is_err());
        assert!(told_once(&mut last, failed()).is_ok());
        assert!(told_once(&mut last, Err("Other.".into())).is_err());
        assert!(told_once(&mut last, Ok(())).is_ok());
        assert!(told_once(&mut last, failed()).is_err());
    }
}
