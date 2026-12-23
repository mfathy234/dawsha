//! The web views. Every value here stays on the window thread.

use crate::page::{self, Pick};
use crate::{event_sender, BrowserEvent, Operation, PaneId, NO_WEBVIEW};
use dawsha_winsafe::webview::{self, PageSignal};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};
use wry::dpi::{LogicalPosition, LogicalSize};
use wry::raw_window_handle::HasWindowHandle;
use wry::{
    NewWindowResponse, PermissionResponse, WebContext, WebView, WebViewBuilder,
    WebViewBuilderExtWindows, WebViewExtWindows,
};

/// A page may open one address a second in the person's own browser, so it cannot flood it.
const POPUP_PAUSE: Duration = Duration::from_secs(1);

struct Entry {
    view: WebView,
    pick: Rc<Pick>,
    _context: WebContext,
}

thread_local! {
    static VIEWS: RefCell<HashMap<PaneId, Rc<Entry>>> = RefCell::new(HashMap::new());
}

pub(crate) fn publish(id: PaneId, event: BrowserEvent) {
    // Sending fails only when no window is listening any more.
    let _ = event_sender().send((id, event));
}

/// Chromium's name for a WebView2 error status, or `None` for a load that was only cancelled.
fn fault(status: i32) -> Option<&'static str> {
    Some(match status {
        1 => "ERR_CERT_COMMON_NAME_INVALID",
        2 => "ERR_CERT_DATE_INVALID",
        3 => "ERR_BAD_SSL_CLIENT_AUTH_CERT",
        4 => "ERR_CERT_REVOKED",
        5 => "ERR_CERT_INVALID",
        6 => "ERR_ADDRESS_UNREACHABLE",
        7 => "ERR_TIMED_OUT",
        8 => "ERR_INVALID_HTTP_RESPONSE",
        9 => "ERR_CONNECTION_ABORTED",
        10 => "ERR_CONNECTION_RESET",
        11 => "ERR_INTERNET_DISCONNECTED",
        12 => "ERR_CONNECTION_REFUSED",
        13 => "ERR_NAME_NOT_RESOLVED",
        14 => return None,
        15 => "ERR_TOO_MANY_REDIRECTS",
        _ => "ERR_FAILED",
    })
}

fn report(id: PaneId, signal: PageSignal) {
    let event = match signal {
        PageSignal::Starting(url) => BrowserEvent::Navigating(url),
        PageSignal::Refused => BrowserEvent::Refused,
        PageSignal::Source { url, back, forward } => BrowserEvent::Address { url, back, forward },
        PageSignal::Completed { url, failure } => {
            BrowserEvent::Loaded(failure.and_then(fault).map(|name| (url, name.to_string())))
        }
        PageSignal::Focused => BrowserEvent::Focused,
    };
    publish(id, event);
}

fn start_failure(error: &str) -> String {
    let lower = error.to_lowercase();
    if lower.contains("webview2") || lower.contains("runtime") {
        NO_WEBVIEW.to_string()
    } else {
        format!("Could not start the browser: {error}")
    }
}

/// Builds the view outside the `VIEWS` borrow: creating it runs window callbacks that may come back here.
pub(super) fn create<W: HasWindowHandle>(
    id: PaneId,
    window: &W,
    profile: &Path,
) -> Result<(), String> {
    if VIEWS.with(|views| views.borrow().contains_key(&id)) {
        return Err("The browser is already open.".to_string());
    }
    let mut context = WebContext::new(Some(profile.to_path_buf()));
    let opened = Cell::new(None);
    let view = WebViewBuilder::new_with_web_context(&mut context)
        .with_url("about:blank")
        .with_visible(false)
        .with_focused(false)
        .with_incognito(true)
        .with_general_autofill_enabled(false)
        .with_browser_accelerator_keys(false)
        .with_devtools(true)
        .with_permission_handler(|_| PermissionResponse::Deny)
        .with_new_window_req_handler(move |url, _| {
            let quiet = opened
                .get()
                .is_none_or(|at: Instant| at.elapsed() >= POPUP_PAUSE);
            if quiet && crate::is_web_url(&url) {
                opened.set(Some(Instant::now()));
                publish(id, BrowserEvent::ExternalLink(url));
            }
            NewWindowResponse::Deny
        })
        .with_download_started_handler(|_, _| false)
        .with_document_title_changed_handler(move |title| publish(id, BrowserEvent::Title(title)))
        .build_as_child(window)
        .map_err(|error| start_failure(&error.to_string()))?;
    let (webview, controller) = (view.webview(), view.controller());
    webview::guard_page(
        &webview,
        &controller,
        crate::navigation_allowed,
        Rc::new(move |signal| report(id, signal)),
    )?;
    page::watch_console(id, &webview)?;
    let entry = Entry {
        view,
        pick: Rc::default(),
        _context: context,
    };
    VIEWS.with(|views| views.borrow_mut().insert(id, Rc::new(entry)));
    Ok(())
}

/// Applies one operation. The entry is taken out of the borrow first, so a callback may come back here.
pub(super) fn operate(id: PaneId, operation: Operation) -> Result<(), String> {
    if operation == Operation::Close {
        let entry = VIEWS.with(|views| views.borrow_mut().remove(&id));
        if let Some(entry) = entry {
            entry.pick.cancel(&entry.view.webview());
        }
        return Ok(());
    }
    let entry = VIEWS
        .with(|views| views.borrow().get(&id).cloned())
        .ok_or_else(|| "The browser is not open.".to_string())?;
    let view = &entry.view;
    match operation {
        Operation::Navigate(url) => {
            if !crate::is_web_url(&url) {
                return Err("Only http and https addresses can be opened.".to_string());
            }
            view.load_url(&url)
        }
        Operation::Bounds {
            x,
            y,
            width,
            height,
        } => view.set_bounds(wry::Rect {
            position: LogicalPosition::new(x, y).into(),
            size: LogicalSize::new(width, height).into(),
        }),
        Operation::Visible(visible) => view.set_visible(visible),
        Operation::Back => view.go_back(),
        Operation::Forward => view.go_forward(),
        Operation::Reload => view.reload(),
        Operation::DevTools => {
            view.open_devtools();
            Ok(())
        }
        Operation::Focus => view.focus(),
        Operation::FocusWindow => view.focus_parent(),
        Operation::Pick(request) => {
            page::pick(id, view.webview(), Rc::clone(&entry.pick), request);
            Ok(())
        }
        Operation::CancelPick => {
            entry.pick.cancel(&view.webview());
            Ok(())
        }
        Operation::Screenshot(request) => {
            page::screenshot(id, &view.webview(), request);
            Ok(())
        }
        Operation::Close => Ok(()),
    }
    .map_err(|error| format!("The browser operation failed: {error}"))
}
