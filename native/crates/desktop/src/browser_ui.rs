//! The built-in browser's state and messages. There is one native page for the window, so this is kept once, not per
//! project.

use dawsha_browser::{BrowserEvent, Picked, PickedElement};
use dawsha_core::ids::SessionId;
use iced::widget::{image, Id};
use iced::Rectangle;

/// The address field's id, so opening the tab can focus it.
pub fn address_id() -> Id {
    Id::new("browser-address")
}

/// The pick composer's note field.
pub fn note_id() -> Id {
    Id::new("browser-note")
}

/// A picked element waiting for the user's note.
#[derive(Debug, Clone)]
pub struct Composer {
    /// What the page said about the element.
    pub element: PickedElement,
    /// The page it was picked on.
    pub url: String,
    /// Where its picture was saved.
    pub path: String,
    /// The picture, to show.
    pub preview: image::Handle,
    /// What the user wants changed.
    pub note: String,
    /// The session it goes to.
    pub session: Option<SessionId>,
}

/// A menu the browser has open over its page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowserMenu {
    /// The composer's session list.
    Session,
    /// Which session gets this text.
    Send(String),
}

/// Where the page is and what it shows.
#[derive(Debug, Clone, Default)]
pub struct BrowserUiState {
    /// The address field.
    pub address: String,
    /// The user is writing in the address field, so the page must not replace it.
    pub typing: bool,
    /// The page's address; empty on the blank start page.
    pub url: String,
    /// The page's title.
    pub title: String,
    /// The page is loading.
    pub loading: bool,
    /// Back has somewhere to go.
    pub back: bool,
    /// Forward has somewhere to go.
    pub forward: bool,
    /// The native view exists.
    pub open: bool,
    /// The native view is being made.
    pub opening: bool,
    /// The address to load once it is.
    pub pending: Option<String>,
    /// The page's console errors.
    pub errors: Vec<String>,
    /// Why the last thing did not work.
    pub failure: Option<String>,
    /// The number of the native view; events of another one are dropped.
    pub request: u64,
    /// The room the layout gives the page, in logical window coordinates.
    pub stage: Option<Rectangle>,
    /// What the native view was last told: its place and whether it shows.
    pub shown: Option<(Rectangle, bool)>,
    /// The page has the keyboard.
    pub focused: bool,
    /// The picker is waiting for a click.
    pub picking: bool,
    /// The number of the latest pick.
    pub pick_request: u64,
    /// The address the latest pick started on.
    pub pick_url: String,
    /// The Files folder the latest pick started in.
    pub pick_folder: Option<String>,
    /// The picked element being written about.
    pub composer: Option<Composer>,
    /// The open menu.
    pub menu: Option<BrowserMenu>,
    /// The number of the latest screenshot.
    pub shot_request: u64,
}

/// A browser control, or something that came back.
#[derive(Debug, Clone)]
pub enum BrowserMsg {
    /// The address field changed.
    Address(String),
    /// Enter in the address field.
    Navigate,
    /// Back.
    Back,
    /// Forward.
    Forward,
    /// Reload.
    Reload,
    /// Open the developer tools.
    DevTools,
    /// Send a screenshot to an agent.
    Screenshot,
    /// Send the page's console errors to an agent.
    SendErrors,
    /// Close the browser.
    Close,
    /// Start picking, or cancel it.
    Pick,
    /// The layout gave the page this room.
    Stage(Rectangle),
    /// A click in the window while the page had the keyboard.
    ClickedOutside,
    /// Escape in the window.
    Escape,
    /// An event of the view with this number.
    Event(u64, BrowserEvent),
    /// The data folder for the view with this number is ready.
    Prepared(u64, Result<(), String>),
    /// The view with this number was made.
    Created(u64, Result<(), String>),
    /// An operation on that view ended.
    CommandDone(u64, Result<(), String>),
    /// The picture of the pick with this number was saved.
    PickSaved(u64, Result<String, String>, Box<Picked>),
    /// The screenshot with this number, of this address, was saved.
    ShotSaved(u64, String, Result<String, String>),
    /// The composer's note changed.
    Note(String),
    /// Open the composer's session list.
    SessionMenu,
    /// A session was chosen in the composer.
    ChooseSession(SessionId),
    /// Send the picked element.
    SendPicked,
    /// Drop the picked element.
    DismissPicked,
    /// Put the waiting text into this session's prompt.
    SendTo(SessionId),
    /// Close the open menu.
    CloseMenu,
    /// Open the WebView2 download page.
    InstallWebView,
}
