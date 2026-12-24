//! The WebView2 calls the built-in browser needs that wry does not offer: the page's locks (what may load, what may
//! leave the page) and the DevTools protocol, which runs the element picker, takes screenshots and reads the console
//! without any bridge inside the page.

use std::rc::Rc;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2Controller4, ICoreWebView2Settings4, ICoreWebView2_14, ICoreWebView2_18,
    ICoreWebView2_2, COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_CANCEL,
    COREWEBVIEW2_WEB_ERROR_STATUS, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
};
use webview2_com::{
    take_pwstr, CallDevToolsProtocolMethodCompletedHandler,
    DevToolsProtocolEventReceivedEventHandler, FocusChangedEventHandler,
    HistoryChangedEventHandler, LaunchingExternalUriSchemeEventHandler,
    NavigationCompletedEventHandler, NavigationStartingEventHandler,
    NewWindowRequestedEventHandler, ServerCertificateErrorDetectedEventHandler,
    SourceChangedEventHandler, WebResourceRequestedEventHandler,
};
use windows_core::{Interface, BOOL, HSTRING, PWSTR};

pub use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2, ICoreWebView2Controller};

/// Something the page did, read from WebView2 itself and never from a script in the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageSignal {
    /// The page started to load an allowed address.
    Starting(String),
    /// A navigation, a frame or another program's link was refused.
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
    /// A page load ended; `failure` is the WebView2 error status of one that did not reach a server.
    Completed {
        /// The address that was loading.
        url: String,
        /// Why it failed, if it did.
        failure: Option<i32>,
    },
    /// The page took the keyboard.
    Focused,
}

/// Receives the page's signals on the window thread.
pub type Report = Rc<dyn Fn(PageSignal)>;

fn failed(error: windows_core::Error) -> String {
    format!("Could not lock down the browser. Update the WebView2 runtime. ({error})")
}

/// Locks a new web view down before it loads anything: only addresses `allow` accepts (the second argument is true for
/// a frame), no other programs, no certificate exceptions, no page messages, no host objects, no context menu and no
/// dropped files. Every step must succeed, otherwise the view must not be used.
#[allow(unsafe_code)]
pub fn guard_page(
    webview: &ICoreWebView2,
    controller: &ICoreWebView2Controller,
    allow: fn(&str, bool) -> bool,
    report: Report,
) -> Result<(), String> {
    lock_settings(webview, controller)?;
    guard_navigation(webview, allow, &report)?;
    guard_outside(webview, &report)?;
    watch_address(webview, controller, report)
}

/// No page messages, host objects, context menu, saved passwords or dropped files.
#[allow(unsafe_code)]
fn lock_settings(
    webview: &ICoreWebView2,
    controller: &ICoreWebView2Controller,
) -> Result<(), String> {
    // SAFETY: COM calls on live interfaces owned by the caller, on the thread that created them.
    unsafe {
        let settings = webview.Settings().map_err(failed)?;
        settings.SetIsWebMessageEnabled(false).map_err(failed)?;
        settings
            .SetAreDefaultContextMenusEnabled(false)
            .map_err(failed)?;
        settings.SetAreHostObjectsAllowed(false).map_err(failed)?;
        settings
            .cast::<ICoreWebView2Settings4>()
            .and_then(|settings| settings.SetIsPasswordAutosaveEnabled(false))
            .map_err(failed)?;
        controller
            .cast::<ICoreWebView2Controller4>()
            .and_then(|controller| controller.SetAllowExternalDrop(false))
            .map_err(failed)
    }
}

#[allow(unsafe_code)]
fn guard_navigation(
    webview: &ICoreWebView2,
    allow: fn(&str, bool) -> bool,
    report: &Report,
) -> Result<(), String> {
    let handler = |in_frame: bool| {
        let report = Rc::clone(report);
        NavigationStartingEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut uri = PWSTR::null();
            // SAFETY: `args` is live for this callback and `uri` is a local out pointer.
            unsafe { args.Uri(&mut uri)? };
            let url = take_pwstr(uri);
            if !allow(&url, in_frame) {
                // SAFETY: the same live `args`.
                unsafe { args.SetCancel(true)? };
                report(PageSignal::Refused);
            } else if !in_frame {
                report(PageSignal::Starting(url));
            }
            Ok(())
        }))
    };
    let mut token = 0;
    // SAFETY: the handlers are owned by WebView2 from here on; `token` is a local out pointer.
    unsafe {
        webview
            .add_NavigationStarting(&handler(false), &mut token)
            .map_err(failed)?;
        webview
            .add_FrameNavigationStarting(&handler(true), &mut token)
            .map_err(failed)
    }
}

#[allow(unsafe_code)]
fn guard_outside(webview: &ICoreWebView2, report: &Report) -> Result<(), String> {
    let report = Rc::clone(report);
    let programs = LaunchingExternalUriSchemeEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args {
            // SAFETY: `args` is live for this callback.
            unsafe { args.SetCancel(true)? };
            report(PageSignal::Refused);
        }
        Ok(())
    }));
    let certificates =
        ServerCertificateErrorDetectedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                // SAFETY: `args` is live for this callback.
                unsafe { args.SetAction(COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_CANCEL)? };
            }
            Ok(())
        }));
    let mut token = 0;
    // SAFETY: the handlers are owned by WebView2 from here on; `token` is a local out pointer.
    unsafe {
        webview
            .cast::<ICoreWebView2_18>()
            .and_then(|webview| webview.add_LaunchingExternalUriScheme(&programs, &mut token))
            .map_err(failed)?;
        webview
            .cast::<ICoreWebView2_14>()
            .and_then(|webview| {
                webview.add_ServerCertificateErrorDetected(&certificates, &mut token)
            })
            .map_err(failed)
    }
}

#[allow(unsafe_code)]
fn source_signal(webview: &ICoreWebView2) -> windows_core::Result<PageSignal> {
    let mut uri = PWSTR::null();
    let (mut back, mut forward) = (BOOL::default(), BOOL::default());
    // SAFETY: `webview` is live and every out pointer is a local.
    unsafe {
        webview.Source(&mut uri)?;
        webview.CanGoBack(&mut back)?;
        webview.CanGoForward(&mut forward)?;
    }
    Ok(PageSignal::Source {
        url: take_pwstr(uri),
        back: back.as_bool(),
        forward: forward.as_bool(),
    })
}

#[allow(unsafe_code)]
fn watch_address(
    webview: &ICoreWebView2,
    controller: &ICoreWebView2Controller,
    report: Report,
) -> Result<(), String> {
    let sink = Rc::clone(&report);
    let source = SourceChangedEventHandler::create(Box::new(move |webview, _| {
        if let Some(webview) = webview {
            sink(source_signal(&webview)?);
        }
        Ok(())
    }));
    let sink = Rc::clone(&report);
    let history = HistoryChangedEventHandler::create(Box::new(move |webview, _| {
        if let Some(webview) = webview {
            sink(source_signal(&webview)?);
        }
        Ok(())
    }));
    let sink = Rc::clone(&report);
    let completed = NavigationCompletedEventHandler::create(Box::new(move |webview, args| {
        let (Some(webview), Some(args)) = (webview, args) else {
            return Ok(());
        };
        let mut success = BOOL::default();
        let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
        let mut uri = PWSTR::null();
        let mut http = 0;
        // SAFETY: `webview` and `args` are live for this callback and every out pointer is a local.
        unsafe {
            args.IsSuccess(&mut success)?;
            args.WebErrorStatus(&mut status)?;
            webview.Source(&mut uri)?;
            if let Ok(args) = args.cast::<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2NavigationCompletedEventArgs2>() {
                args.HttpStatusCode(&mut http)?;
            }
        }
        sink(PageSignal::Completed {
            url: take_pwstr(uri),
            failure: (!success.as_bool() && http == 0).then_some(status.0),
        });
        Ok(())
    }));
    let focus = FocusChangedEventHandler::create(Box::new(move |_, _| {
        report(PageSignal::Focused);
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: the handlers are owned by WebView2 from here on; `token` is a local out pointer.
    unsafe {
        webview
            .add_SourceChanged(&source, &mut token)
            .map_err(failed)?;
        webview
            .add_HistoryChanged(&history, &mut token)
            .map_err(failed)?;
        webview
            .add_NavigationCompleted(&completed, &mut token)
            .map_err(failed)?;
        controller.add_GotFocus(&focus, &mut token).map_err(failed)
    }
}

/// Calls one DevTools protocol method of the page. `done` gets the answer's JSON later, on the window thread; this
/// never waits for it.
#[allow(unsafe_code)]
pub fn call_devtools(
    webview: &ICoreWebView2,
    method: &str,
    params: &str,
    done: Box<dyn FnOnce(Result<String, String>)>,
) -> Result<(), String> {
    let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
        move |result: windows_core::Result<()>, json: String| {
            done(result.map(|()| json).map_err(|error| error.to_string()));
            Ok(())
        },
    ));
    // SAFETY: both strings outlive the call, and WebView2 keeps its own reference to the handler.
    unsafe {
        webview.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(params), &handler)
    }
    .map_err(|error| error.to_string())
}

/// Calls `handler` with the parameters' JSON of every DevTools protocol event named `event`.
#[allow(unsafe_code)]
pub fn on_devtools_event(
    webview: &ICoreWebView2,
    event: &str,
    handler: Box<dyn Fn(String)>,
) -> Result<(), String> {
    let received = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args {
            let mut json = PWSTR::null();
            // SAFETY: `args` is live for this callback and `json` is a local out pointer.
            unsafe { args.ParameterObjectAsJson(&mut json)? };
            handler(take_pwstr(json));
        }
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: the event name outlives the call; the handler is owned by WebView2 from here on.
    unsafe {
        webview
            .GetDevToolsProtocolEventReceiver(&HSTRING::from(event))
            .and_then(|receiver| receiver.add_DevToolsProtocolEventReceived(&received, &mut token))
    }
    .map_err(|error| error.to_string())
}

/// What a preview of untrusted HTML asks of the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewSignal {
    /// The person clicked a link that would leave the preview.
    Link(String),
    /// The preview took the keyboard.
    Focused,
}

/// Locks down a view that shows untrusted HTML, before it loads any: no scripts, no frames, no navigation away from
/// what `stays` accepts, no new windows, and every request `loads` refuses is answered here and never leaves. Every step
/// must succeed, otherwise the view must not be used.
#[allow(unsafe_code)]
pub fn guard_preview(
    webview: &ICoreWebView2,
    controller: &ICoreWebView2Controller,
    stays: fn(&str) -> bool,
    loads: fn(&str) -> bool,
    report: Rc<dyn Fn(PreviewSignal)>,
) -> Result<(), String> {
    lock_settings(webview, controller)?;
    // SAFETY: COM calls on the live interface, on the thread that created it.
    unsafe {
        let settings = webview.Settings().map_err(failed)?;
        settings.SetIsScriptEnabled(false).map_err(failed)?;
        settings.SetAreDevToolsEnabled(false).map_err(failed)?;
        settings.SetIsStatusBarEnabled(false).map_err(failed)?;
    }
    guard_outside(webview, &(Rc::new(|_| {}) as Report))?;
    guard_links(webview, stays, &report)?;
    guard_requests(webview, loads)?;
    let focus = FocusChangedEventHandler::create(Box::new(move |_, _| {
        report(PreviewSignal::Focused);
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: the handler is owned by WebView2 from here on; `token` is a local out pointer.
    unsafe { controller.add_GotFocus(&focus, &mut token).map_err(failed) }
}

#[allow(unsafe_code)]
fn guard_links(
    webview: &ICoreWebView2,
    stays: fn(&str) -> bool,
    report: &Rc<dyn Fn(PreviewSignal)>,
) -> Result<(), String> {
    let sink = Rc::clone(report);
    let leaving = NavigationStartingEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else {
            return Ok(());
        };
        let mut uri = PWSTR::null();
        let (mut clicked, mut redirected) = (BOOL::default(), BOOL::default());
        // SAFETY: `args` is live for this callback and every out pointer is a local.
        unsafe {
            args.Uri(&mut uri)?;
            args.IsUserInitiated(&mut clicked)?;
            args.IsRedirected(&mut redirected)?;
        }
        let url = take_pwstr(uri);
        if !stays(&url) {
            // SAFETY: the same live `args`.
            unsafe { args.SetCancel(true)? };
            // A page that sends itself away (a meta refresh) is no click and opens nothing.
            if clicked.as_bool() && !redirected.as_bool() {
                sink(PreviewSignal::Link(url));
            }
        }
        Ok(())
    }));
    let frames = NavigationStartingEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args {
            // SAFETY: `args` is live for this callback.
            unsafe { args.SetCancel(true)? };
        }
        Ok(())
    }));
    let sink = Rc::clone(report);
    let windows = NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else {
            return Ok(());
        };
        let mut uri = PWSTR::null();
        let mut clicked = BOOL::default();
        // SAFETY: `args` is live for this callback and every out pointer is a local.
        unsafe {
            args.SetHandled(true)?;
            args.Uri(&mut uri)?;
            args.IsUserInitiated(&mut clicked)?;
        }
        let url = take_pwstr(uri);
        if clicked.as_bool() {
            sink(PreviewSignal::Link(url));
        }
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: the handlers are owned by WebView2 from here on; `token` is a local out pointer.
    unsafe {
        webview
            .add_NavigationStarting(&leaving, &mut token)
            .map_err(failed)?;
        webview
            .add_FrameNavigationStarting(&frames, &mut token)
            .map_err(failed)?;
        webview
            .add_NewWindowRequested(&windows, &mut token)
            .map_err(failed)
    }
}

#[allow(unsafe_code)]
fn guard_requests(webview: &ICoreWebView2, loads: fn(&str) -> bool) -> Result<(), String> {
    // SAFETY: a query on the live view.
    let environment = unsafe {
        webview
            .cast::<ICoreWebView2_2>()
            .and_then(|webview| webview.Environment())
            .map_err(failed)?
    };
    let blocked = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else {
            return Ok(());
        };
        let mut uri = PWSTR::null();
        // SAFETY: `args` is live for this callback and `uri` is a local out pointer.
        unsafe { args.Request()?.Uri(&mut uri)? };
        if !loads(&take_pwstr(uri)) {
            // SAFETY: the environment and `args` are live; a response without a body needs no stream.
            unsafe {
                let refusal = environment.CreateWebResourceResponse(
                    None,
                    403,
                    &HSTRING::from("Blocked"),
                    &HSTRING::new(),
                )?;
                args.SetResponse(&refusal)?;
            }
        }
        Ok(())
    }));
    let mut token = 0;
    // SAFETY: the filter's text outlives the call; the handler is owned by WebView2 from here on.
    unsafe {
        webview
            .AddWebResourceRequestedFilter(
                &HSTRING::from("*"),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
            )
            .map_err(failed)?;
        webview
            .add_WebResourceRequested(&blocked, &mut token)
            .map_err(failed)
    }
}
