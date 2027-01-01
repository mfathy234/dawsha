//! The built-in browser: its address rules, what it says to an agent, and control of the native web view.

mod address;
mod pick;
mod preview;
mod text;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod page;
#[cfg(windows)]
mod windows;
#[cfg(target_os = "macos")]
use mac as native;
#[cfg(target_os = "macos")]
use raw_window_handle::HasWindowHandle;
#[cfg(windows)]
use windows as native;
#[cfg(windows)]
use wry::raw_window_handle::HasWindowHandle;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub use address::{is_web_url, navigation_allowed, parse_browser_address, MAX_URL_LENGTH};
pub use pick::{clip_element, read_picked_element, PageBounds, PickedElement};
pub use preview::{load_of, AssetReader, Load, PreviewPage};
pub use text::{
    element_message, errors_message, record_console_error, screenshot_message, MAX_CONSOLE_ERRORS,
};

/// An identifier for one live web view.
pub type PaneId = u64;

/// What a page without a web view is told.
pub const NO_WEBVIEW: &str = "The built-in browser needs WebView2. Install it from https://developer.microsoft.com/microsoft-edge/webview2/.";

/// A picked element with its picture, taken from the page itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Picked {
    /// What the page said about it.
    pub element: PickedElement,
    /// Its picture as PNG bytes.
    pub png: Vec<u8>,
}

/// What a web view reports to the window.
#[derive(Debug, Clone, PartialEq)]
pub enum BrowserEvent {
    /// The page started to load.
    Navigating(String),
    /// The address or the history changed, also without a load.
    Address {
        /// The address shown.
        url: String,
        /// Whether Back has somewhere to go.
        back: bool,
        /// Whether Forward has somewhere to go.
        forward: bool,
    },
    /// The load ended; the address and Chromium's name for the fault of one that failed.
    Loaded(Option<(String, String)>),
    /// The document title changed.
    Title(String),
    /// Something that is not an http or https address was refused.
    Refused,
    /// A popup asked for a web address, to open in the system browser.
    ExternalLink(String),
    /// One console error with its source and line.
    ConsoleError(String),
    /// The answer to a pick; `None` when it was cancelled in the page.
    Picked(u64, Result<Option<Box<Picked>>, String>),
    /// The answer to a screenshot request, as PNG bytes.
    Captured(u64, Result<Vec<u8>, String>),
    /// The page took the keyboard.
    Focused,
}

/// Something done to a live web view.
#[derive(Debug, Clone, PartialEq)]
pub enum Operation {
    /// Load an http or https address.
    Navigate(String),
    /// Move the view, in logical window coordinates.
    Bounds {
        /// Left offset.
        x: f32,
        /// Top offset.
        y: f32,
        /// Width.
        width: f32,
        /// Height.
        height: f32,
    },
    /// Show or hide the view.
    Visible(bool),
    /// One step back.
    Back,
    /// One step forward.
    Forward,
    /// Load the page again.
    Reload,
    /// Open the developer tools.
    DevTools,
    /// Give the page the keyboard.
    Focus,
    /// Give the keyboard back to the window.
    FocusWindow,
    /// Start the element picker.
    Pick(u64),
    /// Stop the element picker.
    CancelPick,
    /// Take a picture of the visible page.
    Screenshot(u64),
    /// Destroy the view; its cookies and storage are in memory only and go with it.
    Close,
}

static EVENTS: OnceLock<tokio::sync::broadcast::Sender<(PaneId, BrowserEvent)>> = OnceLock::new();

/// The channel page events arrive on.
pub fn event_sender() -> tokio::sync::broadcast::Sender<(PaneId, BrowserEvent)> {
    EVENTS
        .get_or_init(|| tokio::sync::broadcast::channel(512).0)
        .clone()
}

#[cfg(any(windows, target_os = "macos"))]
fn publish(id: PaneId, event: BrowserEvent) {
    // Sending fails only when no window is listening any more.
    let _ = event_sender().send((id, event));
}

/// The WebView2 user data folder beneath the app's data folder.
pub fn profile_directory(data_directory: &Path) -> PathBuf {
    data_directory.join("dawsha-browser")
}

/// Creates a hidden web view inside the window. Runs on the window thread.
#[cfg(any(windows, target_os = "macos"))]
pub fn create<W: HasWindowHandle>(id: PaneId, window: &W, profile: &Path) -> Result<(), String> {
    native::create(id, window, profile)
}

/// Web views exist only on Windows and macOS.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn create<W: ?Sized>(_id: PaneId, _window: &W, _profile: &Path) -> Result<(), String> {
    Err(NO_WEBVIEW.to_string())
}

/// Creates a hidden, locked-down view of untrusted HTML; [`operate`] moves, shows and closes it. Runs on the window
/// thread.
#[cfg(any(windows, target_os = "macos"))]
pub fn create_preview<W: HasWindowHandle>(
    id: PaneId,
    window: &W,
    profile: &Path,
    page: PreviewPage,
) -> Result<(), String> {
    native::create_preview(id, window, profile, page)
}

/// Web views exist only on Windows and macOS.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn create_preview<W: ?Sized>(
    _id: PaneId,
    _window: &W,
    _profile: &Path,
    _page: PreviewPage,
) -> Result<(), String> {
    Err(NO_WEBVIEW.to_string())
}

/// The preview's user data folder, apart from the browser's.
pub fn preview_directory(data_directory: &Path) -> PathBuf {
    data_directory.join("dawsha-preview")
}

/// Runs an operation on the thread that owns the web view.
#[cfg(any(windows, target_os = "macos"))]
pub fn operate(id: PaneId, operation: Operation) -> Result<(), String> {
    native::operate(id, operation)
}

/// Web views exist only on Windows and macOS.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn operate(_id: PaneId, _operation: Operation) -> Result<(), String> {
    Err(NO_WEBVIEW.to_string())
}
