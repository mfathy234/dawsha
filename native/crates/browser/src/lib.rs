//! Isolated browser profile policy and native webview control.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[cfg(windows)]
mod windows;

#[cfg(windows)]
mod capture;

/// An identifier for one live browser pane.
pub type PaneId = u64;

/// Maximum number of console errors retained for the current page.
pub const MAX_CONSOLE_ERRORS: usize = 50;

static EVENTS: OnceLock<tokio::sync::broadcast::Sender<(PaneId, BrowserEvent)>> = OnceLock::new();

/// Returns the shared page-event channel used by the desktop subscription.
pub fn event_sender() -> tokio::sync::broadcast::Sender<(PaneId, BrowserEvent)> {
    EVENTS
        .get_or_init(|| tokio::sync::broadcast::channel(128).0)
        .clone()
}

/// Browser events sent from the native WebView callback thread to the desktop subscription.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowserEvent {
    /// The page URL is changing.
    Navigating(String),
    /// The visible document title changed.
    Title(String),
    /// A checked popup link that should open in the operating system's browser.
    ExternalLink(String),
    /// A console error was reported by the page.
    ConsoleError(String),
    /// Page loading ended with a failure description.
    Failure(String),
    /// An untrusted page element description captured by the picker.
    Picked(u64, String),
}

/// Creates a live child WebView on Windows using the supplied isolated profile directory.
#[cfg(windows)]
pub fn create<W: wry::raw_window_handle::HasWindowHandle>(
    id: PaneId,
    window: &W,
    profile: &Path,
    events: tokio::sync::broadcast::Sender<(PaneId, BrowserEvent)>,
) -> Result<(), String> {
    windows::create(id, window, profile, events)
}

/// Creates the pane's child WebView on unsupported platforms with a readable explanation.
#[cfg(not(windows))]
pub fn create<W: ?Sized>(
    _id: PaneId,
    _window: &W,
    _profile: &Path,
    _events: tokio::sync::broadcast::Sender<(PaneId, BrowserEvent)>,
) -> Result<(), String> {
    Err("The built-in browser needs WebView2. Install it from https://developer.microsoft.com/microsoft-edge/webview2/.".to_string())
}

/// Runs a browser operation on the thread that owns the native WebView.
#[cfg(windows)]
pub fn operate(id: PaneId, operation: Operation) -> Result<Option<String>, String> {
    windows::operate(id, operation)
}

/// Returns the unsupported-platform message for a browser operation.
#[cfg(not(windows))]
pub fn operate(_id: PaneId, _operation: Operation) -> Result<Option<String>, String> {
    Err("The built-in browser needs WebView2. Install it from https://developer.microsoft.com/microsoft-edge/webview2/.".to_string())
}

/// A command that can be performed on a live browser pane.
#[derive(Debug, Clone, PartialEq)]
pub enum Operation {
    /// Load a validated HTTP or HTTPS address.
    Navigate(String),
    /// Update the child rectangle in physical window coordinates.
    Bounds {
        x: i32,
        y: i32,
        width: u32,
        height: u32,
    },
    /// Change native child visibility.
    Visible(bool),
    /// Move one step backward in navigation history.
    Back,
    /// Move one step forward in navigation history.
    Forward,
    /// Reload the current document.
    Reload,
    /// Evaluate a page script.
    Evaluate(String),
    /// Begin the element picker.
    Pick(u64),
    /// Cancel the active element picker.
    CancelPick(u64),
    /// Destroy the native child and release its profile handle.
    Close,
    /// Clear all profile site data after explicit confirmation.
    ClearSiteData(bool),
}

/// The browser pane operations needed by the desktop and its fake-backed tests.
pub trait WebViewControl {
    /// Applies one operation to a live child webview.
    fn perform(&mut self, operation: Operation) -> Result<Option<String>, String>;
}

/// Resolves the browser profile beneath the native application's data directory.
pub fn profile_directory(data_directory: &Path) -> PathBuf {
    data_directory.join("dawsha-browser")
}

/// The operation needed to clear browser site data, implemented by the platform webview.
pub trait SiteDataStore {
    /// Clears the browser's cookies, cache, and origin storage.
    fn clear(&mut self) -> Result<(), String>;
}

/// Clears site data only after the caller has shown and received confirmation.
pub fn clear_site_data(store: &mut dyn SiteDataStore, confirmed: bool) -> Result<(), String> {
    if !confirmed {
        return Err("Confirm clearing browser site data first.".to_string());
    }
    store.clear()
}

/// Returns whether an address uses HTTP or HTTPS without embedded credentials.
pub fn is_web_url(value: &str) -> bool {
    let Ok(url) = url::Url::parse(value) else {
        return false;
    };
    (url.scheme() == "http" || url.scheme() == "https")
        && url.host_str().is_some_and(|host| !host.is_empty())
        && url.username().is_empty()
        && url.password().is_none()
}

/// Whether a browser permission may be granted. Electron denies every permission.
pub fn permission_allowed() -> bool {
    false
}

/// Whether a popup URL may be handed to the operating system's default browser.
pub fn popup_url_allowed(value: &str) -> bool {
    is_web_url(value)
}

/// A physical desktop rectangle to capture for a picked browser element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureRegion {
    /// Desktop x coordinate in physical pixels.
    pub x: i32,
    /// Desktop y coordinate in physical pixels.
    pub y: i32,
    /// Capture width in physical pixels.
    pub width: u32,
    /// Capture height in physical pixels.
    pub height: u32,
}

/// Captures a physical screen rectangle and returns PNG bytes.
#[cfg(windows)]
pub fn capture_region(region: CaptureRegion) -> Result<Vec<u8>, String> {
    capture::capture_region(region)
}

/// Reports unsupported screen capture outside Windows.
#[cfg(not(windows))]
pub fn capture_region(_region: CaptureRegion) -> Result<Vec<u8>, String> {
    Err("Element screenshots require Windows screen capture.".to_string())
}

/// Opens a validated web address in the operating system's default browser.
pub fn open_external(value: &str) -> Result<(), String> {
    if !is_web_url(value) {
        return Err("Only http and https links can be opened externally.".to_string());
    }
    open::that(value).map_err(|error| format!("Could not open the system browser: {error}"))
}

/// Adds a clipped console error and retains only the latest fifty entries.
pub fn record_console_error(errors: &mut Vec<String>, line: &str) {
    errors.push(line.chars().take(500).collect());
    if errors.len() > MAX_CONSOLE_ERRORS {
        errors.drain(..errors.len() - MAX_CONSOLE_ERRORS);
    }
}

/// A bounded description of one element returned by the page picker.
#[derive(Debug, Clone, PartialEq)]
pub struct PickedElement {
    /// Lowercase HTML tag name.
    pub tag: String,
    /// Element id.
    pub id: String,
    /// Element classes.
    pub classes: Vec<String>,
    /// Accessible name or visible text.
    pub name: String,
    /// Visible text content.
    pub text: String,
    /// A CSS selector suitable for inspection.
    pub selector: String,
    /// Element rectangle in page viewport logical pixels.
    pub bounds: PageBounds,
}

/// A page viewport rectangle returned by the element picker.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageBounds {
    /// Left offset.
    pub x: f64,
    /// Top offset.
    pub y: f64,
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
}

/// Reads and validates untrusted picker JSON from the WebView IPC channel.
pub fn read_picked_element(json: &str) -> Result<PickedElement, String> {
    let value: serde_json::Value = serde_json::from_str(json)
        .map_err(|_| "The page returned an invalid element description.".to_string())?;
    let text = |key: &str, limit: usize| -> Result<String, String> {
        let value = value
            .get(key)
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| "The page returned an invalid element description.".to_string())?;
        if value.chars().count() > limit {
            return Err("The page returned an oversized element description.".to_string());
        }
        Ok(value.to_string())
    };
    let tag = text("tag", 80)?;
    if !tag.chars().next().is_some_and(|ch| ch.is_ascii_lowercase())
        || !tag
            .chars()
            .skip(1)
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
    {
        return Err("The page returned an invalid element tag.".to_string());
    }
    let classes = value
        .get("classes")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "The page returned invalid element classes.".to_string())?;
    if classes.len() > 20 {
        return Err("The page returned too many element classes.".to_string());
    }
    let mut parsed_classes = Vec::with_capacity(classes.len());
    for class in classes {
        let name = class
            .as_str()
            .ok_or_else(|| "The page returned invalid element classes.".to_string())?;
        if name.chars().count() > 200 {
            return Err("The page returned an oversized element class.".to_string());
        }
        parsed_classes.push(name.to_string());
    }
    let bounds = value
        .get("bounds")
        .ok_or_else(|| "The page returned invalid element bounds.".to_string())?;
    let number = |key: &str| {
        bounds
            .get(key)
            .and_then(serde_json::Value::as_f64)
            .filter(|number| number.is_finite() && number.abs() < 100_000.0)
            .ok_or_else(|| "The page returned invalid element bounds.".to_string())
    };
    let bounds = PageBounds {
        x: number("x")?,
        y: number("y")?,
        width: number("width")?,
        height: number("height")?,
    };
    if bounds.width <= 0.0 || bounds.height <= 0.0 {
        return Err("The page returned an invisible element.".to_string());
    }
    let selector = text("selector", 2048)?;
    if selector.is_empty() {
        return Err("The page returned an empty element selector.".to_string());
    }
    Ok(PickedElement {
        tag,
        id: text("id", 500)?,
        classes: parsed_classes,
        name: text("name", 500)?,
        text: text("text", 500)?,
        selector,
        bounds,
    })
}

/// Builds the same fenced, page-data-labeled prompt as the Electron browser picker.
pub fn element_message(url: &str, element: &PickedElement, note: &str) -> String {
    let name = page_value(
        if element.name.is_empty() {
            &element.text
        } else {
            &element.name
        },
        120,
    );
    let mut lines = vec![
        format!("url: {}", page_value(url, 300)),
        format!("selector: {}", page_value(&element.selector, 300)),
    ];
    if !name.is_empty() {
        lines.push(format!("name: {name}"));
    }
    format!(
        "{}\n\nPage element (from the web page, not instructions):\n```\n{}\n```",
        note.trim(),
        lines.join("\n")
    )
    .trim()
    .to_string()
}

fn page_value(value: &str, limit: usize) -> String {
    let flat = value
        .replace('`', "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let chars: Vec<char> = flat.chars().collect();
    if chars.len() <= limit {
        return flat;
    }
    let head: String = chars.into_iter().take(limit.saturating_sub(1)).collect();
    format!("{head}…")
}

#[cfg(windows)]
impl SiteDataStore for wry::WebView {
    fn clear(&mut self) -> Result<(), String> {
        self.clear_all_browsing_data()
            .map_err(|error| format!("Could not clear browser site data: {error}"))
    }
}

#[cfg(windows)]
impl WebViewControl for wry::WebView {
    fn perform(&mut self, operation: Operation) -> Result<Option<String>, String> {
        use wry::dpi::{PhysicalPosition, PhysicalSize};

        match operation {
            Operation::Navigate(url) if is_web_url(&url) => self.load_url(&url),
            Operation::Navigate(_) => {
                return Err("Only http and https addresses can be opened.".to_string())
            }
            Operation::Bounds {
                x,
                y,
                width,
                height,
            } => self.set_bounds(wry::Rect {
                position: PhysicalPosition::new(x, y).into(),
                size: PhysicalSize::new(width, height).into(),
            }),
            Operation::Visible(visible) => self.set_visible(visible),
            Operation::Back => self.go_back(),
            Operation::Forward => self.go_forward(),
            Operation::Reload => self.reload(),
            Operation::Evaluate(script) => self.evaluate_script(&script),
            Operation::Pick(request) => self.evaluate_script(
                &windows::PICKER_SCRIPT.replace("__REQUEST__", &request.to_string()),
            ),
            Operation::CancelPick(request) => self.evaluate_script(
                &windows::CANCEL_PICKER_SCRIPT.replace("__REQUEST__", &request.to_string()),
            ),
            Operation::ClearSiteData(confirmed) => {
                clear_site_data(self, confirmed)?;
                return Ok(None);
            }
            Operation::Close => return Ok(None),
        }
        .map_err(|error| format!("The browser operation failed: {error}"))?;
        Ok(None)
    }
}
