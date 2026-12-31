//! The WebKit view behind the built-in browser on macOS, with the locks the Windows one has: what may load, what may
//! leave the page, and scripts of ours that run apart from the page's own. Everything here stays on the main thread.

mod answers;
mod dialogs;
mod guard;
mod view;

pub use answers::{Answer, Answers};

use answers::{Scheme, SchemeState};
use block2::RcBlock;
use guard::{Guard, GuardState};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage, NSView};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{
    ns_string, NSDictionary, NSError, NSNumber, NSObjectNSKeyValueCoding,
    NSObjectNSKeyValueObserverRegistration, NSObjectProtocol, NSString, NSURLRequest, NSURL,
};
use objc2_web_kit::{
    WKContentRuleList, WKContentRuleListStore, WKContentWorld, WKSnapshotConfiguration,
    WKUserScript, WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::path::Path;
use std::rc::Rc;
use view::PageView;

const CONSOLE: &str = "dawshaConsole";
const PICKER_WORLD: &str = "dawsha";
const NOT_MAIN: &str = "The browser can only be used from the window.";

/// Something the page did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signal {
    /// The page started to load an allowed address.
    Starting(String),
    /// A navigation or a frame was refused.
    Refused,
    /// The address or the history changed, also without a page load.
    Source {
        /// The address shown.
        url: String,
        /// Whether there is a page to go back to.
        back: bool,
        /// Whether there is a page to go forward to.
        forward: bool,
    },
    /// A page load ended; `failure` is the `NSURLError` code of one that failed, 0 for another reason.
    Completed {
        /// The address that was loading.
        url: String,
        /// Why it failed, if it did.
        failure: Option<isize>,
    },
    /// The document title changed.
    Title(String),
    /// The page took the keyboard.
    Focused,
    /// The page asked for a new window; none is made.
    Popup(String),
    /// The person clicked a link that would leave a preview.
    Link(String),
    /// A line from the console script. The page can write here too, so it is only ever shown.
    Console(String),
}

/// Receives the page's signals on the main thread.
pub type Report = Rc<dyn Fn(Signal)>;

/// What a view may do.
pub struct Rules {
    /// Whether an address may load; the second argument is true for a frame.
    pub allow: fn(&str, bool) -> bool,
    /// Runs in every page before its own scripts and may post lines to the message handler `dawshaConsole`.
    pub console_script: &'static str,
}

/// How a preview of untrusted HTML is locked.
pub struct PreviewRules {
    /// The scheme its requests use. Nothing else can load.
    pub scheme: &'static str,
    /// Whether the view may navigate there.
    pub stays: fn(&str) -> bool,
    /// The address of the page itself.
    pub document: &'static str,
    /// Answers a request, away from the main thread.
    pub answers: Answers,
}

/// One live web view inside the window. Dropping it closes the page.
pub struct Page {
    view: Retained<PageView>,
    guard: Retained<Guard>,
    parent: Retained<NSView>,
    /// The script world of `run_apart`. WebKit forgets a named world, and what is in it, once nobody holds it.
    apart: Retained<WKContentWorld>,
}

#[allow(unsafe_code)]
fn parent_of<W: HasWindowHandle>(window: &W) -> Result<Retained<NSView>, String> {
    let handle = window.window_handle().map_err(|error| error.to_string())?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return Err("The window has no view for the browser.".to_string());
    };
    // SAFETY: an AppKit handle points at a live NSView while it is borrowed, and retaining keeps it alive after that.
    unsafe { Retained::retain(handle.ns_view.as_ptr().cast::<NSView>()) }
        .ok_or_else(|| "The window has no view for the browser.".to_string())
}

/// A configuration that keeps cookies and storage in memory only.
#[allow(unsafe_code)]
fn private_configuration(mtm: MainThreadMarker) -> Retained<WKWebViewConfiguration> {
    // SAFETY: plain setters on a new configuration, on the main thread.
    unsafe {
        let configuration = WKWebViewConfiguration::new(mtm);
        configuration.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
        configuration
    }
}

impl Page {
    /// Opens a hidden, empty page inside `window`.
    #[allow(unsafe_code)]
    pub fn open<W: HasWindowHandle>(
        window: &W,
        rules: Rules,
        report: Report,
    ) -> Result<Self, String> {
        let mtm = MainThreadMarker::new().ok_or(NOT_MAIN)?;
        let parent = parent_of(window)?;
        let configuration = private_configuration(mtm);
        let guard = Guard::new(mtm, GuardState::page(rules.allow, Rc::clone(&report)));
        // SAFETY: main-thread calls on live objects. `developerExtrasEnabled` is a boolean preference, and it is what
        // makes the inspector available.
        unsafe {
            configuration.preferences().setValue_forKey(
                Some(&NSNumber::new_bool(true)),
                ns_string!("developerExtrasEnabled"),
            );
            let scripts = configuration.userContentController();
            let world = WKContentWorld::pageWorld(mtm);
            scripts.addScriptMessageHandler_contentWorld_name(
                ProtocolObject::from_ref(&*guard),
                &world,
                &NSString::from_str(CONSOLE),
            );
            scripts.addUserScript(
                &WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
                    WKUserScript::alloc(mtm),
                    &NSString::from_str(rules.console_script),
                    WKUserScriptInjectionTime::AtDocumentStart,
                    false,
                    &world,
                ),
            );
        }
        let page = Self::place(mtm, parent, &configuration, guard, report);
        // SAFETY: the selector is checked first; it exists from macOS 13.3.
        unsafe {
            if page.view.respondsToSelector(sel!(setInspectable:)) {
                page.view.setInspectable(true);
            }
        }
        Ok(page)
    }

    /// Opens a hidden view of untrusted HTML: no scripts, no frames, nothing from the network. The page loads once the
    /// rule that blocks every request is in force; `store` is where WebKit keeps that rule.
    #[allow(unsafe_code)]
    pub fn open_preview<W: HasWindowHandle>(
        window: &W,
        store: &Path,
        rules: PreviewRules,
        report: Report,
    ) -> Result<Self, String> {
        let mtm = MainThreadMarker::new().ok_or(NOT_MAIN)?;
        let parent = parent_of(window)?;
        let configuration = private_configuration(mtm);
        let guard = Guard::new(mtm, GuardState::preview(rules.stays, Rc::clone(&report)));
        let scheme = Scheme::new(mtm, SchemeState::new(rules.answers));
        // SAFETY: main-thread calls on live objects; the scheme is not one WebKit handles itself.
        unsafe {
            configuration
                .defaultWebpagePreferences()
                .setAllowsContentJavaScript(false);
            configuration.setURLSchemeHandler_forURLScheme(
                Some(ProtocolObject::from_ref(&*scheme)),
                &NSString::from_str(rules.scheme),
            );
        }
        let page = Self::place(mtm, parent, &configuration, guard, report);
        page.load_locked(mtm, store, rules.scheme, rules.document)?;
        Ok(page)
    }

    /// Blocks every request but the preview's own, then loads the page. Without the rule nothing is loaded.
    #[allow(unsafe_code)]
    fn load_locked(
        &self,
        mtm: MainThreadMarker,
        store: &Path,
        scheme: &str,
        document: &'static str,
    ) -> Result<(), String> {
        let rules = format!(
            r#"[{{"trigger":{{"url-filter":".*"}},"action":{{"type":"block"}}}},
{{"trigger":{{"url-filter":"^{scheme}:"}},"action":{{"type":"ignore-previous-rules"}}}},
{{"trigger":{{"url-filter":"^data:"}},"action":{{"type":"ignore-previous-rules"}}}}]"#
        );
        let view = self.view.clone();
        let compiled = RcBlock::new(move |list: *mut WKContentRuleList, _: *mut NSError| {
            // SAFETY: WebKit hands over a live list or null, on the main thread; the view is retained by this block.
            unsafe {
                if let Some(list) = list.as_ref() {
                    view.configuration()
                        .userContentController()
                        .addContentRuleList(list);
                    load(&view, document);
                } else {
                    view.loadHTMLString_baseURL(
                        ns_string!("The preview could not be locked down, so it is not shown."),
                        None,
                    );
                }
            }
        });
        // SAFETY: main-thread calls; the store keeps the block until it has called it.
        unsafe {
            WKContentRuleListStore::storeWithURL(
                Some(&NSURL::fileURLWithPath(&NSString::from_str(
                    &store.to_string_lossy(),
                ))),
                mtm,
            )
            .ok_or("The preview could not be locked down.")?
            .compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
                Some(ns_string!("dawsha-preview")),
                Some(&NSString::from_str(&rules)),
                Some(&compiled),
            );
        }
        Ok(())
    }

    #[allow(unsafe_code)]
    fn place(
        mtm: MainThreadMarker,
        parent: Retained<NSView>,
        configuration: &WKWebViewConfiguration,
        guard: Retained<Guard>,
        report: Report,
    ) -> Self {
        let view = PageView::new(mtm, configuration, parent.clone(), report);
        // SAFETY: main-thread calls on live objects. `Drop` takes the guard off again before either goes.
        unsafe {
            view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*guard)));
            view.setUIDelegate(Some(ProtocolObject::from_ref(&*guard)));
            for key in guard::WATCHED {
                view.addObserver_forKeyPath_options_context(
                    &guard,
                    &NSString::from_str(key),
                    objc2_foundation::NSKeyValueObservingOptions::New,
                    std::ptr::null_mut(),
                );
            }
        }
        view.setHidden(true);
        parent.addSubview(&view);
        // SAFETY: a main-thread call.
        let apart =
            unsafe { WKContentWorld::worldWithName(&NSString::from_str(PICKER_WORLD), mtm) };
        Self {
            view,
            guard,
            parent,
            apart,
        }
    }

    /// Loads an address the caller has checked.
    pub fn navigate(&self, url: &str) {
        self.guard.ivars_state().person_navigated();
        load(&self.view, url);
    }

    /// Moves the view, in points from the window's top left corner.
    pub fn set_bounds(&self, x: f64, y: f64, width: f64, height: f64) {
        self.view
            .setFrame(CGRect::new(CGPoint::new(x, y), CGSize::new(width, height)));
    }

    /// Shows or hides the view. A page that failed to load stays hidden, since what is in it is the page before.
    pub fn set_visible(&self, visible: bool) {
        if !visible {
            self.focus_window_if_held();
        }
        self.guard.ivars_state().show(&self.view, visible);
    }

    /// One step back.
    #[allow(unsafe_code)]
    pub fn back(&self) {
        // SAFETY: a main-thread call on the live view.
        unsafe { self.view.goBack() };
    }

    /// One step forward.
    #[allow(unsafe_code)]
    pub fn forward(&self) {
        // SAFETY: a main-thread call on the live view.
        unsafe { self.view.goForward() };
    }

    /// Loads the page again, or tries the address that failed again.
    #[allow(unsafe_code)]
    pub fn reload(&self) {
        match self.guard.ivars_state().failed() {
            Some(url) => load(&self.view, &url),
            // SAFETY: a main-thread call on the live view.
            None => unsafe {
                self.view.reload();
            },
        }
    }

    /// Opens Safari's inspector for the page, in a window of its own.
    #[allow(unsafe_code)]
    pub fn open_devtools(&self) {
        // SAFETY: `_inspector` returns an object or nil, `show` and `detach` take nothing, and each is checked first.
        unsafe {
            if !self.view.respondsToSelector(sel!(_inspector)) {
                return;
            }
            let inspector: Option<Retained<AnyObject>> = msg_send![&*self.view, _inspector];
            if let Some(inspector) = inspector {
                for (selector, detach) in [(sel!(detach), true), (sel!(show), false)] {
                    let known: bool = msg_send![&*inspector, respondsToSelector: selector];
                    if known && detach {
                        let _: () = msg_send![&*inspector, detach];
                    } else if known {
                        let _: () = msg_send![&*inspector, show];
                    }
                }
            }
        }
    }

    /// Gives the page the keyboard.
    pub fn focus(&self) {
        if let Some(window) = self.view.window() {
            window.makeFirstResponder(Some(&self.view));
        }
    }

    /// Gives the keyboard back to the window.
    pub fn focus_window(&self) {
        if let Some(window) = self.parent.window() {
            window.makeFirstResponder(Some(&self.parent));
        }
    }

    fn focus_window_if_held(&self) {
        if self.view.holds_keyboard() {
            self.focus_window();
        }
    }

    /// Runs `body` as an async function in a script world the page cannot reach. `done` gets the string it returns.
    #[allow(unsafe_code)]
    pub fn run_apart(&self, body: &str, done: impl Fn(Result<String, String>) + 'static) {
        let answered = RcBlock::new(move |value: *mut AnyObject, error: *mut NSError| {
            // SAFETY: WebKit hands over live objects or null for the length of this call.
            let (value, error) = unsafe { (value.as_ref(), error.as_ref()) };
            done(
                match (
                    value.and_then(|value| value.downcast_ref::<NSString>()),
                    error,
                ) {
                    (Some(text), None) => Ok(text.to_string()),
                    (_, Some(error)) => Err(error.localizedDescription().to_string()),
                    (None, None) => Err("The page gave no answer.".to_string()),
                },
            );
        });
        // SAFETY: main-thread calls on the live view; WebKit copies the block.
        unsafe {
            self.view
                .callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                    &NSString::from_str(body),
                    None,
                    None,
                    &self.apart,
                    Some(&answered),
                );
        }
    }

    /// Whether there is a loaded page to look at.
    #[allow(unsafe_code)]
    pub fn has_page(&self) -> bool {
        // SAFETY: a main-thread call on the live view.
        self.guard.ivars_state().failed().is_none() && unsafe { self.view.URL() }.is_some()
    }

    /// Takes a PNG picture of the visible page, or of the part at `(x, y, width, height)`.
    #[allow(unsafe_code)]
    pub fn picture(
        &self,
        part: Option<(f64, f64, f64, f64)>,
        done: impl Fn(Option<Vec<u8>>) + 'static,
    ) {
        let taken = RcBlock::new(move |image: *mut NSImage, _: *mut NSError| {
            // SAFETY: WebKit hands over a live image or null for the length of this call.
            done(unsafe { image.as_ref() }.and_then(png));
        });
        // SAFETY: main-thread calls on live objects; WebKit copies the block.
        unsafe {
            let configuration = WKSnapshotConfiguration::new(self.view.mtm());
            if let Some((x, y, width, height)) = part {
                configuration.setRect(CGRect::new(CGPoint::new(x, y), CGSize::new(width, height)));
            }
            self.view
                .takeSnapshotWithConfiguration_completionHandler(Some(&configuration), &taken);
        }
    }
}

#[allow(unsafe_code)]
fn load(view: &WKWebView, url: &str) {
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) {
        // SAFETY: a main-thread call on the live view.
        unsafe { view.loadRequest(&NSURLRequest::requestWithURL(&url)) };
    }
}

#[allow(unsafe_code)]
fn png(image: &NSImage) -> Option<Vec<u8>> {
    let bitmap = NSBitmapImageRep::imageRepWithData(&*image.TIFFRepresentation()?)?;
    // SAFETY: PNG needs no properties, so none has a wrong type.
    let data = unsafe {
        bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }?;
    Some(data.to_vec()).filter(|bytes| !bytes.is_empty())
}

impl Drop for Page {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        self.focus_window_if_held();
        // SAFETY: main-thread calls on live objects; the observers are the ones `place` added.
        unsafe {
            self.view.stopLoading();
            self.view.setNavigationDelegate(None);
            self.view.setUIDelegate(None);
            for key in guard::WATCHED {
                self.view
                    .removeObserver_forKeyPath(&self.guard, &NSString::from_str(key));
            }
            self.view
                .configuration()
                .userContentController()
                .removeAllScriptMessageHandlers();
        }
        self.view.removeFromSuperview();
    }
}
