//! Pip in the window: the companion's picture at this moment, and a click on Pip opens the session
//! that waits for the user. The art itself is `ui::pip`.

use crate::app::{App, Msg};
use crate::ui::pip::{art, Pip};
use iced::widget::mouse_area;
use iced::Element;

/// Pip as a widget of `size` pixels square. A click on Pip is `Msg::PetPressed`.
pub fn pip(pip: Pip, size: f32) -> Element<'static, Msg> {
    mouse_area(art(pip, size)).on_press(Msg::PetPressed).into()
}

/// Pip's picture for the window's companion, drawn at the moment it is asked for.
pub fn pip_for(app: &App, now: std::time::Instant) -> Pip {
    Pip {
        mood: app.companion.mood(now),
        breath: app.companion.breath(),
        lift: app.companion.lift(),
    }
}
