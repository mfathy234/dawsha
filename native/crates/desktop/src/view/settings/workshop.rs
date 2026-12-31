//! The Workshop's view, look, scenery and light on the Appearance page; the same choices stand on the Workshop itself.

use super::{line, Item, Keys};
use crate::app::workshop::WorkshopMsg;
use crate::app::{App, Msg};
use crate::ui::{self, Choice, Look};
use crate::workshop::Mode;

/// How wide the view's choice is, the same as the three under it.
const CHOICE: f32 = 200.0;

pub(super) fn rows<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let hints = [
        "How the building is made and furnished.",
        "What stands round the building and shows through its windows.",
        "Automatic is day in a light theme and night in a dark one.",
    ];
    let views = Mode::ALL.map(|one| Choice::new(one.id(), one.name()));
    let held = app.settings.workshop.view.id();
    let view = ui::select_field(look, views.into(), held, CHOICE, |id| {
        Msg::Workshop(WorkshopMsg::View(Mode::from_id(Some(id.as_str()))))
    });
    let hint = "3D is the building. Flat shows the same rooms as a plain page.";
    let view = line(look, "View", Some(hint.into()), view, Keys::default());
    let rest = crate::view::workshop::pickers(app, look)
        .into_iter()
        .zip(hints)
        .map(|((name, field), hint)| line(look, name, Some(hint.into()), field, Keys::default()));
    std::iter::once(view).chain(rest).collect()
}
