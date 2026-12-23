//! Pip in the window: the companion's picture at this moment, and a click on Pip opens the session
//! that waits for the user. The art itself is `ui::pip`.

use crate::app::{App, Msg, PipMsg};
use crate::companion_prefs::minute_of_day;
use crate::settings::Accent;
use crate::ui::pip::{art, Pip};
use iced::widget::mouse_area;
use iced::Element;

/// How far the eyes move toward the pointer, in the picture's own units.
const EYE_REACH: f32 = 3.0;

/// Pip as a widget of `size` pixels square. A click on Pip is `Msg::PetPressed`.
pub fn pip(pip: Pip, size: f32) -> Element<'static, Msg> {
    let art = mouse_area(art(pip, size)).on_press(Msg::PetPressed);
    crate::ui::focus::stop(art)
        .press(|| vec![Msg::PetPressed])
        .into()
}

/// The floating Pip: press to drag it, right-click for its menu; its eyes follow the pointer.
pub fn floating(app: &App, at: (f32, f32), now: std::time::Instant) -> Element<'static, Msg> {
    let size = app.settings.pip.size.pixels();
    let mut picture = pip_for(app, now);
    if let Some(cursor) = app
        .pip_ui
        .cursor
        .filter(|_| !app.reduced_motion && app.settings.pip.reacts)
    {
        let (x, y) = (cursor.x - at.0 - size / 2.0, cursor.y - at.1 - size / 2.0);
        let far = x.hypot(y);
        if far > 1.0 {
            let reach = (far / 200.0).min(1.0) * EYE_REACH;
            picture.look = (x / far * reach, y / far * reach);
        }
    }
    let art = mouse_area(art(picture, size))
        .on_press(Msg::Pip(PipMsg::Press))
        .on_release(Msg::Pip(PipMsg::Release))
        .on_right_press(Msg::Pip(PipMsg::Menu))
        .interaction(iced::mouse::Interaction::Grab);
    crate::ui::focus::stop(art)
        .press(|| vec![Msg::PetPressed])
        .into()
}

/// Pip's picture for the window's companion, drawn at the moment it is asked for.
pub fn pip_for(app: &App, now: std::time::Instant) -> Pip {
    let prefs = &app.settings.pip;
    Pip {
        mood: if app.pip_ui.napping {
            crate::companion::Mood::Sleeping
        } else {
            prefs.mood(app.companion.mood(now), minute_of_day())
        },
        look: (0.0, 0.0),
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
