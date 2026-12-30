//! The main window without Windows' title bar: moving it by the free places at its top, and its three buttons.

use super::{App, Msg};
use dawsha_winsafe::frame::{self, Buttons};
use iced::window;
use iced::Task;
use iced_runtime::window::raw_window_handle::RawWindowHandle;
use std::time::{Duration, Instant};

/// The width of one window button, and of the three.
pub const BUTTON: f32 = 46.0;
const ROOM: f32 = 3.0 * BUTTON;

/// What the main window's own title bar needs to know.
#[derive(Debug, Default)]
pub struct TitleBar {
    /// Whether Windows' title bar is gone, so the window draws its buttons itself.
    pub merged: bool,
    pub maximized: bool,
    /// When a free place was last pressed, for telling a double click.
    pressed: Option<Instant>,
    /// What Windows was last asked for; `Some(None)` is its own title bar.
    asked: Option<Option<Buttons>>,
}

#[derive(Debug, Clone)]
pub enum TitleMsg {
    /// A free place at the window's top was pressed.
    Press,
    /// The same with the right button: the window's system menu.
    Menu,
    Minimize,
    /// Maximizes the window, or brings its size back.
    Maximize,
    Close,
    /// Whether the window is maximized now.
    Maximized(bool),
    /// Whether the window is without Windows' title bar now.
    Merged(bool),
}

fn wrap(message: TitleMsg) -> Msg {
    Msg::Title(message)
}

/// The buttons the settings ask for; none leaves Windows' own title bar.
fn wanted(settings: &crate::settings::Settings) -> Option<Buttons> {
    settings.merged_title_bar.then_some(Buttons {
        width: BUTTON as u16,
        height: height(settings.appearance.framed()) as u16,
        inset: crate::ui::paper::insets().right as u16,
    })
}

/// How high the window buttons are: the top bar without its line, or the Sidebar frame's row.
pub fn height(framed: bool) -> f32 {
    if framed {
        crate::theme::FRAME_BAR
    } else {
        crate::theme::TOP_BAR - 1.0
    }
}

fn hwnd(window: &dyn window::Window) -> Option<isize> {
    match window.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => Some(handle.hwnd.get()),
        _ => None,
    }
}

/// Takes the title bar off or puts it back, on the thread the window belongs to.
fn apply(id: window::Id, buttons: Option<Buttons>) -> Task<Msg> {
    window::run(id, move |window| {
        hwnd(window).is_some_and(|hwnd| frame::apply(hwnd, buttons))
    })
    .map(|merged| wrap(TitleMsg::Merged(merged)))
}

/// Gives the window that [`open`] readied another title bar when the settings ask for one.
pub(super) fn sync(app: &mut App) -> Task<Msg> {
    let wanted = wanted(&app.settings);
    let Some(id) = app
        .main_window
        .filter(|_| app.title_bar.asked.is_some_and(|asked| asked != wanted))
    else {
        return Task::none();
    };
    app.title_bar.asked = Some(wanted);
    apply(id, wanted)
}

/// Readies the new main window `id` and then shows it, so its first picture already has the right title bar.
pub fn open(app: &mut App, id: window::Id, show: bool) -> Task<Msg> {
    let wanted = wanted(&app.settings);
    app.title_bar.asked = Some(wanted);
    let ready = apply(id, wanted);
    if show {
        ready.chain(window::set_mode(id, window::Mode::Windowed))
    } else {
        ready
    }
}

/// Whether a press at `now` is the second of a double click.
fn doubled(before: Option<Instant>, now: Instant, longest: Duration) -> bool {
    before.is_some_and(|before| now.duration_since(before) <= longest)
}

pub(super) fn update(app: &mut App, message: TitleMsg) -> Task<Msg> {
    let Some(id) = app.main_window else {
        return Task::none();
    };
    match message {
        TitleMsg::Press => {
            let now = Instant::now();
            // The second press must not start a drag: Windows would bring a maximized window back at the first move.
            if doubled(app.title_bar.pressed, now, frame::double_click_time()) {
                app.title_bar.pressed = None;
                return window::toggle_maximize(id);
            }
            app.title_bar.pressed = Some(now);
            window::drag(id)
        }
        TitleMsg::Menu => window::show_system_menu(id),
        TitleMsg::Minimize => window::minimize(id, true),
        TitleMsg::Maximize => window::toggle_maximize(id),
        TitleMsg::Close => super::windows::window_event(app, id, window::Event::CloseRequested),
        TitleMsg::Maximized(maximized) => {
            app.title_bar.maximized = maximized;
            Task::none()
        }
        TitleMsg::Merged(merged) => {
            app.title_bar.merged = merged;
            super::panes::resize_all(app);
            Task::none()
        }
    }
}

/// The window was moved: the next press starts anew.
pub(super) fn moved(app: &mut App) {
    app.title_bar.pressed = None;
}

/// Asks whether the window is maximized, which decides its middle button's face.
pub(super) fn resized(app: &App, id: window::Id) -> Task<Msg> {
    if !app.title_bar.merged {
        return Task::none();
    }
    window::is_maximized(id).map(|maximized| wrap(TitleMsg::Maximized(maximized)))
}

impl App {
    /// The room the window's own buttons take at its top end corner; nothing under Windows' title bar.
    pub fn caption_room(&self) -> f32 {
        if self.title_bar.merged {
            ROOM
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_quick_second_press_is_a_double_click() {
        let (first, longest) = (Instant::now(), Duration::from_millis(500));
        assert!(!doubled(None, first, longest));
        assert!(doubled(
            Some(first),
            first + Duration::from_millis(200),
            longest
        ));
        assert!(!doubled(
            Some(first),
            first + Duration::from_millis(501),
            longest
        ));
    }
}
