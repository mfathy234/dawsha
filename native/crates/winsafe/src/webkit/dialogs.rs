//! The questions a page may ask: alert, confirm, prompt and choosing files, as sheets on the window.

use block2::RcBlock;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSControlStateValueOn, NSModalResponse, NSModalResponseOK,
    NSOpenPanel, NSTextField,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{ns_string, NSArray, NSString, NSURL};
use objc2_web_kit::{WKOpenPanelParameters, WKWebView};
use std::cell::Cell;
use std::rc::Rc;

/// How much of a page's message is shown.
const MESSAGE: usize = 1000;

pub(super) enum Kind {
    Alert,
    Confirm,
    Prompt(String),
}

/// Shows the page's message. `done` gets the answer, `None` for Cancel. A page the person has silenced, or one that is
/// not on the screen, is answered at once.
#[allow(unsafe_code)]
pub(super) fn ask(
    view: &WKWebView,
    quiet: &Rc<Cell<bool>>,
    message: &NSString,
    kind: Kind,
    done: impl Fn(Option<String>) + 'static,
) {
    let window = view.window().filter(|_| !quiet.get() && !view.isHidden());
    let Some(window) = window else {
        return done(None);
    };
    let alert = NSAlert::new(view.mtm());
    alert.setMessageText(ns_string!("The page says"));
    let message: String = message.to_string().chars().take(MESSAGE).collect();
    alert.setInformativeText(&NSString::from_str(&message));
    alert.addButtonWithTitle(ns_string!("OK"));
    if !matches!(kind, Kind::Alert) {
        alert.addButtonWithTitle(ns_string!("Cancel"));
    }
    alert.setShowsSuppressionButton(true);
    if let Some(button) = alert.suppressionButton() {
        button.setTitle(ns_string!("Do not let this page show more messages"));
    }
    let field = match kind {
        Kind::Prompt(text) => Some(text_field(view.mtm(), &text)),
        _ => None,
    };
    alert.setAccessoryView(field.as_deref().map(|field| field as _));
    let (quiet, shown) = (Rc::clone(quiet), alert.clone());
    let ended = RcBlock::new(move |answer: NSModalResponse| {
        let silenced = shown
            .suppressionButton()
            .is_some_and(|button| button.state() == NSControlStateValueOn);
        quiet.set(silenced);
        let text = field.as_ref().map(|field| field.stringValue().to_string());
        done((answer == NSAlertFirstButtonReturn).then(|| text.unwrap_or_default()));
    });
    alert.beginSheetModalForWindow_completionHandler(&window, Some(&ended));
}

fn text_field(mtm: MainThreadMarker, text: &str) -> objc2::rc::Retained<NSTextField> {
    let frame = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(260.0, 24.0));
    let field = NSTextField::initWithFrame(NSTextField::alloc(mtm), frame);
    field.setStringValue(&NSString::from_str(text));
    field
}

/// Lets the person choose files for a page's file field; only what they choose is handed over.
#[allow(unsafe_code)]
pub(super) fn choose_files(
    view: &WKWebView,
    parameters: &WKOpenPanelParameters,
    done: RcBlock<dyn Fn(*mut NSArray<NSURL>)>,
) {
    let Some(window) = view.window().filter(|_| !view.isHidden()) else {
        return done.call((std::ptr::null_mut(),));
    };
    let panel = NSOpenPanel::openPanel(view.mtm());
    // SAFETY: main-thread reads of live parameters.
    let (several, folders) = unsafe {
        (
            parameters.allowsMultipleSelection(),
            parameters.allowsDirectories(),
        )
    };
    panel.setAllowsMultipleSelection(several);
    panel.setCanChooseDirectories(folders);
    let shown = panel.clone();
    let ended = RcBlock::new(move |answer: NSModalResponse| {
        let files = (answer == NSModalResponseOK).then(|| shown.URLs());
        done.call((files.as_deref().map_or(std::ptr::null_mut(), |files| {
            std::ptr::from_ref(files).cast_mut()
        }),));
    });
    panel.beginSheetModalForWindow_completionHandler(&window, &ended);
}
