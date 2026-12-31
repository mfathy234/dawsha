//! The web views on macOS. Every value here stays on the window thread.

use crate::pick::{NOTHING_THERE, OUTSIDE, PICK_FAILED};
use crate::preview::{self, PreviewPage};
use crate::text::allowed;
use crate::{
    clip_element, publish, read_picked_element, BrowserEvent, Operation, PaneId, Picked,
    PickedElement,
};
use dawsha_winsafe::webkit::{Answer, Page, PreviewRules, Rules, Signal};
use raw_window_handle::HasWindowHandle;
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

const PICKER: &str = include_str!("picker.js");
const CONSOLE: &str = include_str!("console.js");
/// A page may open one address a second in the person's own browser, so it cannot flood it.
const POPUP_PAUSE: Duration = Duration::from_secs(1);
/// WebKit answers only schemes of its own for an app, so the preview's origin is spelled differently here.
const SCHEME: &str = "dawsha-preview";
const ORIGIN: &str = "dawsha-preview://localhost/";
const DOCUMENT: &str = "dawsha-preview://localhost/?dawsha-page";

struct Entry {
    page: Page,
    /// Raised by every new or cancelled pick, which makes an older answer stale.
    pick: Cell<u64>,
}

thread_local! {
    static VIEWS: RefCell<HashMap<PaneId, Rc<Entry>>> = RefCell::new(HashMap::new());
}

/// Chromium's name for a failed load, as on Windows.
fn fault(code: isize) -> &'static str {
    match code {
        -1001 => "ERR_TIMED_OUT",
        -1003 | -1006 => "ERR_NAME_NOT_RESOLVED",
        -1004 => "ERR_CONNECTION_REFUSED",
        -1005 => "ERR_CONNECTION_RESET",
        -1007 => "ERR_TOO_MANY_REDIRECTS",
        -1009 => "ERR_INTERNET_DISCONNECTED",
        -1011 => "ERR_INVALID_HTTP_RESPONSE",
        -1200 => "ERR_SSL_PROTOCOL_ERROR",
        -1201 | -1204 => "ERR_CERT_DATE_INVALID",
        -1202 | -1203 => "ERR_CERT_AUTHORITY_INVALID",
        -1205 | -1206 => "ERR_BAD_SSL_CLIENT_AUTH_CERT",
        _ => "ERR_FAILED",
    }
}

/// Lets one address through after a pause, and only a web address.
fn opens(last: &Cell<Option<Instant>>, web: bool) -> bool {
    let quiet = last.get().is_none_or(|at| at.elapsed() >= POPUP_PAUSE);
    if quiet && web {
        last.set(Some(Instant::now()));
    }
    quiet && web
}

pub(super) fn create<W: HasWindowHandle>(
    id: PaneId,
    window: &W,
    _profile: &Path,
) -> Result<(), String> {
    if VIEWS.with(|views| views.borrow().contains_key(&id)) {
        return Err("The browser is already open.".to_string());
    }
    let (opened, rate) = (Cell::new(None), RefCell::new((Instant::now(), 0)));
    let report = move |signal| {
        let event = match signal {
            Signal::Starting(url) => BrowserEvent::Navigating(url),
            Signal::Refused => BrowserEvent::Refused,
            Signal::Source { url, back, forward } => BrowserEvent::Address { url, back, forward },
            Signal::Completed { url, failure } => {
                BrowserEvent::Loaded(failure.map(|code| (url, fault(code).to_string())))
            }
            Signal::Title(title) => BrowserEvent::Title(title),
            Signal::Focused => BrowserEvent::Focused,
            Signal::Popup(url) if opens(&opened, crate::is_web_url(&url)) => {
                BrowserEvent::ExternalLink(url)
            }
            Signal::Console(line) if allowed(&rate) => {
                BrowserEvent::ConsoleError(line.chars().take(500).collect())
            }
            Signal::Popup(_) | Signal::Link(_) | Signal::Console(_) => return,
        };
        publish(id, event);
    };
    let rules = Rules {
        allow: crate::navigation_allowed,
        console_script: CONSOLE,
    };
    keep(id, Page::open(window, rules, Rc::new(report)))
}

fn keep(id: PaneId, page: Result<Page, String>) -> Result<(), String> {
    let page = page.map_err(|error| format!("Could not start the browser: {error}"))?;
    let entry = Entry {
        page,
        pick: Cell::new(0),
    };
    VIEWS.with(|views| views.borrow_mut().insert(id, Rc::new(entry)));
    Ok(())
}

/// The address the preview's rules are written for.
fn shared(url: &str) -> String {
    match url.strip_prefix(ORIGIN) {
        Some(rest) => format!("{}{rest}", preview::ORIGIN),
        None => url.to_string(),
    }
}

fn answer(page: &PreviewPage, url: &str) -> Answer {
    let answer = preview::answer(page, &shared(url));
    Answer {
        status: answer.status,
        headers: answer
            .headers
            .into_iter()
            .map(|(name, value)| (name, value.replace(preview::ORIGIN, ORIGIN)))
            .collect(),
        body: answer.body,
    }
}

/// A view for untrusted HTML that keeps nothing.
pub(super) fn create_preview<W: HasWindowHandle>(
    id: PaneId,
    window: &W,
    profile: &Path,
    page: PreviewPage,
) -> Result<(), String> {
    std::fs::create_dir_all(profile)
        .map_err(|error| format!("Could not prepare the preview: {error}"))?;
    let opened = Cell::new(None);
    let report = move |signal| match signal {
        Signal::Focused => publish(id, BrowserEvent::Focused),
        Signal::Link(url) if opens(&opened, preview::leaves_for_web(&url)) => {
            publish(id, BrowserEvent::ExternalLink(url));
        }
        _ => {}
    };
    let rules = PreviewRules {
        scheme: SCHEME,
        stays: |url| preview::stays(&shared(url)),
        document: DOCUMENT,
        answers: Arc::new(move |url| answer(&page, url)),
    };
    keep(
        id,
        Page::open_preview(window, profile, rules, Rc::new(report)),
    )
}

/// Applies one operation. The entry is taken out of the borrow first, so a callback may come back here.
pub(super) fn operate(id: PaneId, operation: Operation) -> Result<(), String> {
    if operation == Operation::Close {
        let entry = VIEWS.with(|views| views.borrow_mut().remove(&id));
        drop(entry);
        return Ok(());
    }
    let entry = VIEWS
        .with(|views| views.borrow().get(&id).cloned())
        .ok_or_else(|| "The browser is not open.".to_string())?;
    let page = &entry.page;
    match operation {
        Operation::Navigate(url) => {
            if !crate::is_web_url(&url) {
                return Err("Only http and https addresses can be opened.".to_string());
            }
            page.navigate(&url);
        }
        Operation::Bounds {
            x,
            y,
            width,
            height,
        } => page.set_bounds(x.into(), y.into(), width.into(), height.into()),
        Operation::Visible(visible) => page.set_visible(visible),
        Operation::Back => page.back(),
        Operation::Forward => page.forward(),
        Operation::Reload => page.reload(),
        Operation::DevTools => page.open_devtools(),
        Operation::Focus => page.focus(),
        Operation::FocusWindow => page.focus_window(),
        Operation::Pick(request) => pick(id, &entry, request),
        Operation::CancelPick => cancel_pick(&entry),
        Operation::Screenshot(request) => screenshot(id, page, request),
        Operation::Close => {}
    }
    Ok(())
}

/// Makes the running pick's answer stale and takes its highlight off the page.
fn cancel_pick(entry: &Entry) {
    entry.pick.set(entry.pick.get().wrapping_add(1));
    entry
        .page
        .run_apart("window.__dawshaCancelPick?.(); return ''", |_| {});
}

/// Runs the picker; its answer arrives as [`BrowserEvent::Picked`].
fn pick(id: PaneId, entry: &Rc<Entry>, request: u64) {
    entry.pick.set(entry.pick.get().wrapping_add(1));
    let generation = entry.pick.get();
    let end = move |result| publish(id, BrowserEvent::Picked(request, result));
    if !entry.page.has_page() {
        return end(Err(PICK_FAILED.to_string()));
    }
    let script = format!(
        "const element = await {}; return JSON.stringify({{ element, width: innerWidth, height: innerHeight }})",
        PICKER.trim()
    );
    let weak = Rc::downgrade(entry);
    entry.page.run_apart(&script, move |answer| {
        let Some(entry) = weak
            .upgrade()
            .filter(|entry| entry.pick.get() == generation)
        else {
            return end(Ok(None));
        };
        match read_answer(answer) {
            Ok(Some((element, part))) => {
                let element = Cell::new(Some(element));
                entry.page.picture(Some(part), move |png| {
                    end(match (png, element.take()) {
                        (Some(png), Some(element)) => Ok(Some(Box::new(Picked { element, png }))),
                        _ => Err(NOTHING_THERE.to_string()),
                    });
                });
            }
            Ok(None) => end(Ok(None)),
            Err(error) => end(Err(error)),
        }
    });
}

type Part = (f64, f64, f64, f64);

fn read_answer(answer: Result<String, String>) -> Result<Option<(PickedElement, Part)>, String> {
    let answer: Value = answer
        .ok()
        .and_then(|json| serde_json::from_str(&json).ok())
        .ok_or_else(|| PICK_FAILED.to_string())?;
    if answer["element"].is_null() {
        return Ok(None);
    }
    let element = read_picked_element(&answer["element"])?;
    let size = |key: &str| answer[key].as_f64().unwrap_or(0.0);
    let part = clip_element(element.bounds, size("width"), size("height"))
        .ok_or_else(|| OUTSIDE.to_string())?;
    Ok(Some((element, (part.x, part.y, part.width, part.height))))
}

/// Takes a picture of the visible page; it arrives as [`BrowserEvent::Captured`].
fn screenshot(id: PaneId, page: &Page, request: u64) {
    let end = move |png: Option<Vec<u8>>| {
        let result = png.ok_or_else(|| NOTHING_THERE.to_string());
        publish(id, BrowserEvent::Captured(request, result));
    };
    if page.has_page() {
        page.picture(None, end);
    } else {
        end(None);
    }
}
