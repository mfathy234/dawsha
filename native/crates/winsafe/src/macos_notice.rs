//! Notifications through the macOS notification center, and what the person does with them.
//!
//! The center knows an app by its bundle and raises an exception in a program without one, so such a program is refused
//! before the center is asked.

use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, AnyThread};
use objc2_foundation::{NSArray, NSBundle, NSError, NSSet, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification, UNNotificationAction,
    UNNotificationActionOptions, UNNotificationCategory, UNNotificationCategoryOptions,
    UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse,
    UNNotificationSound, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};
use std::sync::mpsc::{self, Sender};
use std::sync::OnceLock;
use std::time::Duration;

const ALLOW: &str = "allow";
const DENY: &str = "deny";
const APPROVAL: &str = "approval";
/// How long macOS may take to answer. It takes longer only while it asks the person whether notifications may be shown.
const ANSWER_WAIT: Duration = Duration::from_secs(2);
const NO_BUNDLE: &str = "Notifications are only available in Dawsha.app.";
const TURNED_OFF: &str =
    "Notifications are turned off for Dawsha. Turn them on in System Settings, Notifications.";
const FAILED: &str = "The notification could not be shown.";

/// Told the id of the notice the person chose, and their answer when they pressed a button.
pub type Chosen = fn(&str, Option<bool>);
static CHOSEN: OnceLock<Chosen> = OnceLock::new();

/// One notification.
#[derive(Clone)]
pub struct Notice {
    /// Names the notice when the person chooses it.
    pub id: String,
    /// The first line.
    pub title: String,
    /// The line under the title; left out when empty.
    pub subtitle: String,
    /// The text.
    pub body: String,
    /// Shown without a sound.
    pub silent: bool,
    /// Offers Allow and Deny.
    pub answerable: bool,
}

/// Shows `notice`. The first one makes macOS ask the person for permission, and it is shown once they agree.
pub fn show(notice: Notice, chosen: Chosen) -> Result<(), String> {
    if !in_bundle() {
        return Err(NO_BUNDLE.to_string());
    }
    let center = UNUserNotificationCenter::currentNotificationCenter();
    CHOSEN.get_or_init(|| {
        prepare(&center);
        chosen
    });
    let (sender, receiver) = mpsc::channel();
    let allowed = RcBlock::new(move |granted: Bool, _error: *mut NSError| {
        if granted.as_bool() {
            add(&notice, sender.clone());
        } else {
            let _ = sender.send(Err(TURNED_OFF.to_string()));
        }
    });
    center.requestAuthorizationWithOptions_completionHandler(
        UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
        &allowed,
    );
    if objc2_foundation::MainThreadMarker::new().is_some() {
        // The window never waits.
        return Ok(());
    }
    receiver.recv_timeout(ANSWER_WAIT).unwrap_or(Ok(()))
}

fn in_bundle() -> bool {
    let bundle = NSBundle::mainBundle();
    bundle.bundleIdentifier().is_some() && bundle.bundlePath().to_string().ends_with(".app")
}

/// Sets who hears of clicks, and the buttons of a notice that asks for approval.
fn prepare(center: &UNUserNotificationCenter) {
    let listener = Listener::new();
    center.setDelegate(Some(ProtocolObject::from_ref(&*listener)));
    // The center does not keep its delegate alive, and this one is needed until the app ends.
    std::mem::forget(listener);
    let button = |id, title, options| {
        UNNotificationAction::actionWithIdentifier_title_options(
            &NSString::from_str(id),
            &NSString::from_str(title),
            options,
        )
    };
    // Nobody may allow anything from a locked screen.
    let allow = button(
        ALLOW,
        "Allow",
        UNNotificationActionOptions::AuthenticationRequired,
    );
    let deny = button(DENY, "Deny", UNNotificationActionOptions::empty());
    let approval = UNNotificationCategory::categoryWithIdentifier_actions_intentIdentifiers_options(
        &NSString::from_str(APPROVAL),
        &NSArray::from_retained_slice(&[allow, deny]),
        &NSArray::new(),
        UNNotificationCategoryOptions::empty(),
    );
    center.setNotificationCategories(&NSSet::from_retained_slice(&[approval]));
}

fn add(notice: &Notice, sender: Sender<Result<(), String>>) {
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(&notice.title));
    content.setSubtitle(&NSString::from_str(&notice.subtitle));
    content.setBody(&NSString::from_str(&notice.body));
    if !notice.silent {
        content.setSound(Some(&UNNotificationSound::defaultSound()));
    }
    if notice.answerable {
        content.setCategoryIdentifier(&NSString::from_str(APPROVAL));
    }
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
        &NSString::from_str(&notice.id),
        &content,
        None,
    );
    let added = RcBlock::new(move |error: *mut NSError| {
        let _ = sender.send(if error.is_null() {
            Ok(())
        } else {
            Err(FAILED.to_string())
        });
    });
    UNUserNotificationCenter::currentNotificationCenter()
        .addNotificationRequest_withCompletionHandler(&request, Some(&added));
}

/// The answer behind a pressed part of a notice; None is the notice itself.
fn answer(action: &str) -> Option<bool> {
    match action {
        ALLOW => Some(true),
        DENY => Some(false),
        _ => None,
    }
}

define_class!(
    // SAFETY: NSObject asks nothing of its subclasses, and this one has no fields and no Drop.
    #[unsafe(super(NSObject))]
    #[name = "DawshaNoticeListener"]
    struct Listener;

    // SAFETY: NSObjectProtocol asks nothing more.
    #[allow(unsafe_code)]
    unsafe impl NSObjectProtocol for Listener {}

    // SAFETY: both methods have the documented signatures and call their completion handler once.
    #[allow(unsafe_code)]
    unsafe impl UNUserNotificationCenterDelegate for Listener {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            done: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            // Without this, macOS shows nothing while Dawsha is the active app.
            done.call((UNNotificationPresentationOptions::Banner
                | UNNotificationPresentationOptions::List
                | UNNotificationPresentationOptions::Sound,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn respond(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            done: &DynBlock<dyn Fn()>,
        ) {
            if let Some(chosen) = CHOSEN.get() {
                let id = response.notification().request().identifier();
                chosen(
                    &id.to_string(),
                    answer(&response.actionIdentifier().to_string()),
                );
            }
            done.call(());
        }
    }
);

impl Listener {
    #[allow(unsafe_code)]
    fn new() -> Retained<Self> {
        // SAFETY: `init` of NSObject takes nothing and returns the object it was given.
        unsafe { msg_send![Self::alloc(), init] }
    }
}

#[cfg(test)]
mod tests {
    use super::{answer, show, Notice, NO_BUNDLE};

    #[test]
    fn a_program_outside_a_bundle_is_refused_and_not_stopped() {
        let notice = Notice {
            id: "1".into(),
            title: "Test".into(),
            subtitle: String::new(),
            body: "Test".into(),
            silent: true,
            answerable: false,
        };
        assert_eq!(show(notice, |_, _| {}), Err(NO_BUNDLE.to_string()));
    }

    #[test]
    fn only_the_buttons_carry_an_answer() {
        assert_eq!(answer("allow"), Some(true));
        assert_eq!(answer("deny"), Some(false));
        assert_eq!(
            answer("com.apple.UNNotificationDefaultActionIdentifier"),
            None
        );
    }
}
