//! The Workshop's look, scenery and light on the Appearance page; the same three choices stand on the Workshop itself.

use super::{line, Item, Keys};
use crate::app::App;
use crate::ui::Look;

pub(super) fn rows<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let hints = [
        "How the building is made and furnished.",
        "What stands round the building and shows through its windows.",
        "Automatic is day in a light theme and night in a dark one.",
    ];
    crate::view::workshop::pickers(app, look)
        .into_iter()
        .zip(hints)
        .map(|((name, field), hint)| line(look, name, Some(hint.into()), field, Keys::default()))
        .collect()
}
