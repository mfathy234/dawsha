//! Decides what a page may load and reports what it does.

use super::{dialogs, view::PageView, Report, Signal};
use block2::DynBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject, NSObjectProtocol};
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_foundation::{
    ns_string, NSArray, NSDictionary, NSError, NSHTTPURLResponse, NSString, NSURLErrorDomain,
    NSURLErrorFailingURLErrorKey, NSURL,
};
use objc2_web_kit::{
    WKFrameInfo, WKMediaCaptureType, WKNavigation, WKNavigationAction, WKNavigationActionPolicy,
    WKNavigationDelegate, WKNavigationResponse, WKNavigationResponsePolicy, WKNavigationType,
    WKOpenPanelParameters, WKPermissionDecision, WKScriptMessage, WKScriptMessageHandler,
    WKSecurityOrigin, WKUIDelegate, WKUserContentController, WKWebView, WKWebViewConfiguration,
    WKWindowFeatures,
};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;

/// The properties of the view that are followed.
pub(super) const WATCHED: [&str; 4] = ["URL", "canGoBack", "canGoForward", "title"];
/// WebKit's "allow, but never hand the link to another app" (`_WKNavigationActionPolicyAllowWithoutTryingAppLink`).
const ALLOW_HERE: WKNavigationActionPolicy = WKNavigationActionPolicy(3);
/// `NSURLErrorCancelled`: another load took over, or the person stopped it.
const CANCELLED: isize = -999;
/// How much of a line a page may hand over.
const LINE: usize = 2000;

/// Whether an address may load; the flag is set for a frame inside the page.
type Allow = dyn Fn(&str, bool) -> bool;

pub(super) struct GuardState {
    allow: Box<Allow>,
    preview: bool,
    report: Report,
    failed: RefCell<Option<String>>,
    wanted: Cell<bool>,
    quiet: std::rc::Rc<Cell<bool>>,
}

impl GuardState {
    pub(super) fn page(allow: fn(&str, bool) -> bool, report: Report) -> Self {
        Self::new(allow, false, report)
    }

    pub(super) fn preview(stays: fn(&str) -> bool, report: Report) -> Self {
        Self::new(move |url, frame| !frame && stays(url), true, report)
    }

    fn new(allow: impl Fn(&str, bool) -> bool + 'static, preview: bool, report: Report) -> Self {
        Self {
            allow: Box::new(allow),
            preview,
            report,
            failed: RefCell::default(),
            wanted: Cell::default(),
            quiet: std::rc::Rc::default(),
        }
    }

    /// The address that failed to load, while it is the one shown.
    pub(super) fn failed(&self) -> Option<String> {
        self.failed.borrow().clone()
    }

    /// The person asked for an address, so pages may show messages again.
    pub(super) fn person_navigated(&self) {
        self.quiet.set(false);
    }

    pub(super) fn show(&self, view: &WKWebView, visible: bool) {
        self.wanted.set(visible);
        self.apply(view);
    }

    fn apply(&self, view: &WKWebView) {
        view.setHidden(!self.wanted.get() || self.failed.borrow().is_some());
    }

    fn set_failed(&self, view: &WKWebView, url: Option<String>) {
        *self.failed.borrow_mut() = url;
        self.apply(view);
    }

    fn decide(&self, action: &WKNavigationAction) -> WKNavigationActionPolicy {
        let asked = Asked::read(action);
        if asked.download {
            return WKNavigationActionPolicy::Cancel;
        }
        let Some(frame) = asked.frame else {
            // A new window: allowed here, so that the request for the window itself is what gets answered.
            return ALLOW_HERE;
        };
        if (self.allow)(&asked.url, frame) {
            return ALLOW_HERE;
        }
        if !self.preview {
            (self.report)(Signal::Refused);
        } else if asked.clicked && !frame {
            // A page that sends itself away (a meta refresh) is no click and opens nothing.
            (self.report)(Signal::Link(asked.url));
        }
        WKNavigationActionPolicy::Cancel
    }

    fn popup(&self, action: &WKNavigationAction) {
        let asked = Asked::read(action);
        if !self.preview {
            (self.report)(Signal::Popup(asked.url));
        } else if asked.clicked {
            (self.report)(Signal::Link(asked.url));
        }
    }

    #[allow(unsafe_code)]
    fn source(&self, view: &WKWebView) {
        // SAFETY: main-thread reads of the live view.
        let (back, forward) = unsafe { (view.canGoBack(), view.canGoForward()) };
        (self.report)(Signal::Source {
            url: self.failed().unwrap_or_else(|| address(view)),
            back,
            forward,
        });
    }

    fn ended(&self, view: &WKWebView, error: &NSError) {
        let failure = failure(error);
        let url = failing_address(error).unwrap_or_else(|| address(view));
        if failure.is_some() {
            self.set_failed(view, Some(url.clone()));
            self.source(view);
        }
        (self.report)(Signal::Completed { url, failure });
    }
}

struct Asked {
    url: String,
    /// Whether it is for a frame inside the page; `None` for a new window.
    frame: Option<bool>,
    clicked: bool,
    download: bool,
}

impl Asked {
    #[allow(unsafe_code)]
    fn read(action: &WKNavigationAction) -> Self {
        // SAFETY: main-thread reads of a live action.
        unsafe {
            Self {
                url: action
                    .request()
                    .URL()
                    .and_then(|url| url.absoluteString())
                    .map(|url| url.to_string())
                    .unwrap_or_default(),
                frame: action.targetFrame().map(|frame| !frame.isMainFrame()),
                clicked: action.navigationType() == WKNavigationType::LinkActivated,
                download: action.shouldPerformDownload(),
            }
        }
    }
}

#[allow(unsafe_code)]
fn address(view: &WKWebView) -> String {
    // SAFETY: a main-thread read of the live view.
    unsafe { view.URL() }
        .and_then(|url| url.absoluteString())
        .map(|url| url.to_string())
        .unwrap_or_default()
}

/// The `NSURLError` code of a failed load, 0 for another failure, `None` for a load that was only stopped.
#[allow(unsafe_code)]
fn failure(error: &NSError) -> Option<isize> {
    let domain = error.domain();
    // SAFETY: a constant string of Foundation.
    if *domain == *unsafe { NSURLErrorDomain } {
        return Some(error.code()).filter(|code| *code != CANCELLED);
    }
    // 102: "frame load interrupted", which is what a refused address or download gives.
    let stopped = domain.to_string() == "WebKitErrorDomain" && error.code() == 102;
    (!stopped).then_some(0)
}

#[allow(unsafe_code)]
fn failing_address(error: &NSError) -> Option<String> {
    // SAFETY: a constant string of Foundation.
    let key = unsafe { NSURLErrorFailingURLErrorKey };
    let value = error.userInfo().objectForKey(key)?;
    Some(value.downcast_ref::<NSURL>()?.absoluteString()?.to_string())
}

/// Whether the server asks for the answer to be saved and not shown.
#[allow(unsafe_code)]
fn is_attachment(response: &WKNavigationResponse) -> bool {
    // SAFETY: a main-thread read of a live response.
    unsafe { response.response() }
        .downcast_ref::<NSHTTPURLResponse>()
        .and_then(|response| response.valueForHTTPHeaderField(ns_string!("Content-Disposition")))
        .is_some_and(|value| {
            let value = value.to_string().to_ascii_lowercase();
            value.trim_start().starts_with("attachment")
        })
}

define_class!(
    // SAFETY: NSObject asks nothing of its subclasses, and there is no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "DawshaPageGuard"]
    #[ivars = GuardState]
    pub(super) struct Guard;

    // SAFETY: NSObjectProtocol asks nothing more.
    #[allow(unsafe_code)]
    unsafe impl NSObjectProtocol for Guard {}

    #[allow(unsafe_code)]
    impl Guard {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn changed(
            &self,
            key: Option<&NSString>,
            object: Option<&AnyObject>,
            _change: Option<&NSDictionary>,
            _context: *mut c_void,
        ) {
            let Some(view) = object.and_then(|object| object.downcast_ref::<PageView>()) else {
                return;
            };
            if key.is_some_and(|key| key.to_string() == "title") {
                // SAFETY: a main-thread read of the live view.
                let title = unsafe { view.title() }.map(|title| title.to_string());
                (self.ivars().report)(Signal::Title(title.unwrap_or_default()));
            } else {
                self.ivars().source(view);
            }
        }
    }

    // SAFETY: every method has the documented signature and calls its decision handler exactly once.
    #[allow(unsafe_code)]
    unsafe impl WKNavigationDelegate for Guard {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn navigation(
            &self,
            _view: &WKWebView,
            action: &WKNavigationAction,
            decide: &DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            decide.call((self.ivars().decide(action),));
        }

        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn response(
            &self,
            _view: &WKWebView,
            response: &WKNavigationResponse,
            decide: &DynBlock<dyn Fn(WKNavigationResponsePolicy)>,
        ) {
            // SAFETY: a main-thread read of a live response.
            let shown = unsafe { response.canShowMIMEType() } && !is_attachment(response);
            decide.call((if shown {
                WKNavigationResponsePolicy::Allow
            } else {
                WKNavigationResponsePolicy::Cancel
            },));
        }

        #[unsafe(method(webView:didStartProvisionalNavigation:))]
        fn started(&self, view: &WKWebView, _navigation: Option<&WKNavigation>) {
            let state = self.ivars();
            state.set_failed(view, None);
            (state.report)(Signal::Starting(address(view)));
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn finished(&self, view: &WKWebView, _navigation: Option<&WKNavigation>) {
            (self.ivars().report)(Signal::Completed {
                url: address(view),
                failure: None,
            });
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn not_started(
            &self,
            view: &WKWebView,
            _navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            self.ivars().ended(view, error);
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn broken_off(
            &self,
            view: &WKWebView,
            _navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            self.ivars().ended(view, error);
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn crashed(&self, view: &WKWebView) {
            let (state, url) = (self.ivars(), address(view));
            state.set_failed(view, Some(url.clone()));
            (state.report)(Signal::Completed {
                url,
                failure: Some(0),
            });
        }
    }

    // SAFETY: every method has the documented signature and its completion handler is called exactly once.
    #[allow(unsafe_code)]
    unsafe impl WKUIDelegate for Guard {
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn new_window(
            &self,
            _view: &WKWebView,
            _configuration: &WKWebViewConfiguration,
            action: &WKNavigationAction,
            _features: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            self.ivars().popup(action);
            None
        }

        #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
        fn camera(
            &self,
            _view: &WKWebView,
            _origin: &WKSecurityOrigin,
            _frame: &WKFrameInfo,
            _kind: WKMediaCaptureType,
            decide: &DynBlock<dyn Fn(WKPermissionDecision)>,
        ) {
            decide.call((WKPermissionDecision::Deny,));
        }

        #[unsafe(method(webView:runJavaScriptAlertPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn alert(
            &self,
            view: &WKWebView,
            message: &NSString,
            _frame: &WKFrameInfo,
            done: &DynBlock<dyn Fn()>,
        ) {
            let done = done.copy();
            dialogs::ask(
                view,
                &self.ivars().quiet,
                message,
                dialogs::Kind::Alert,
                move |_| {
                    done.call(());
                },
            );
        }

        #[unsafe(method(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn confirm(
            &self,
            view: &WKWebView,
            message: &NSString,
            _frame: &WKFrameInfo,
            done: &DynBlock<dyn Fn(Bool)>,
        ) {
            let done = done.copy();
            dialogs::ask(
                view,
                &self.ivars().quiet,
                message,
                dialogs::Kind::Confirm,
                move |answer| {
                    done.call((Bool::new(answer.is_some()),));
                },
            );
        }

        #[unsafe(method(webView:runJavaScriptTextInputPanelWithPrompt:defaultText:initiatedByFrame:completionHandler:))]
        fn prompt(
            &self,
            view: &WKWebView,
            message: &NSString,
            text: Option<&NSString>,
            _frame: &WKFrameInfo,
            done: &DynBlock<dyn Fn(*mut NSString)>,
        ) {
            let done = done.copy();
            let text = text.map(|text| text.to_string()).unwrap_or_default();
            dialogs::ask(
                view,
                &self.ivars().quiet,
                message,
                dialogs::Kind::Prompt(text),
                move |answer| {
                    let answer = answer.map(|answer| NSString::from_str(&answer));
                    done.call((answer.as_deref().map_or(std::ptr::null_mut(), |text| {
                        std::ptr::from_ref(text).cast_mut()
                    }),));
                },
            );
        }

        #[unsafe(method(webView:runOpenPanelWithParameters:initiatedByFrame:completionHandler:))]
        fn choose_files(
            &self,
            view: &WKWebView,
            parameters: &WKOpenPanelParameters,
            _frame: &WKFrameInfo,
            done: &DynBlock<dyn Fn(*mut NSArray<NSURL>)>,
        ) {
            dialogs::choose_files(view, parameters, done.copy());
        }
    }

    // SAFETY: the method has the documented signature.
    #[allow(unsafe_code)]
    unsafe impl WKScriptMessageHandler for Guard {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn message(&self, _scripts: &WKUserContentController, message: &WKScriptMessage) {
            // SAFETY: a main-thread read of a live message.
            let body = unsafe { message.body() };
            if let Some(line) = body.downcast_ref::<NSString>() {
                let line = line.to_string().chars().take(LINE).collect();
                (self.ivars().report)(Signal::Console(line));
            }
        }
    }
);

impl Guard {
    #[allow(unsafe_code)]
    pub(super) fn new(mtm: MainThreadMarker, state: GuardState) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(state);
        // SAFETY: `init` of NSObject takes nothing and returns the object it was given.
        unsafe { msg_send![super(this), init] }
    }

    pub(super) fn ivars_state(&self) -> &GuardState {
        self.ivars()
    }
}
