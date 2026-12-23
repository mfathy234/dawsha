//! Pip in the window: the companion's picture at this moment, and a click on Pip opens the session
//! that waits for the user. The art itself is `ui::pip`.

use crate::app::{App, Msg};
use crate::companion_prefs::minute_of_day;
use crate::settings::Accent;
use crate::ui::pip::{art, Pip};
use iced::widget::mouse_area;
use iced::Element;

/// Pip as a widget of `size` pixels square. A click on Pip is `Msg::PetPressed`.
pub fn pip(pip: Pip, size: f32) -> Element<'static, Msg> {
    mouse_area(art(pip, size)).on_press(Msg::PetPressed).into()
}

/// Pip's picture for the window's companion, drawn at the moment it is asked for.
pub fn pip_for(app: &App, now: std::time::Instant) -> Pip {
    let prefs = &app.settings.pip;
    Pip {
        mood: prefs.mood(app.companion.mood(now), minute_of_day()),
        breath: app.companion.breath(),
        lift: if prefs.reacts {
            app.companion.lift()
        } else {
            0.0
        },
        coat: prefs.worn(app.settings.accent == Accent::Ember),
        accessory: prefs.accessory,
    }
}
