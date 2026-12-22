//! Settings > Keyboard shortcuts.

use super::{Block, Item, Keys};
use crate::app::{App, Msg};
use crate::ui::Look;

pub(super) fn blocks<'a>(app: &App, look: &Look) -> Vec<Block<'a>> {
    let (tools, rows) = crate::view::shortcut_settings::parts(app, look);
    let items: Vec<Item<'a>> = rows
        .into_iter()
        .map(|row| {
            let keys = Keys {
                activate: Some(row.record),
                back: row.reset,
                next: None::<Msg>,
            };
            Item::new(row.words, row.face, keys)
        })
        .collect();
    vec![Block::Free(tools), Block::Panel(items)]
}
