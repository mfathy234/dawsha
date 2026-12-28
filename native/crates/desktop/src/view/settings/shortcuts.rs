//! Settings > Keyboard shortcuts.

use super::{Block, Item, Keys};
use crate::app::{App, Msg};
use crate::ui::Look;

pub(super) fn blocks<'a>(app: &App, look: &Look) -> Vec<Block<'a>> {
    let (tools, rows) = crate::view::shortcut_settings::parts(app, look);
    let mut groups: Vec<(&'static str, Vec<Item<'a>>)> = Vec::new();
    for row in rows {
        let keys = Keys {
            activate: Some(row.record),
            back: row.reset,
            next: None::<Msg>,
        };
        let item = Item::new(row.words, row.face, keys);
        match groups.last_mut().filter(|(group, _)| *group == row.group) {
            Some((_, items)) => items.push(item),
            None => groups.push((row.group, vec![item])),
        }
    }
    let panels = groups
        .into_iter()
        .map(|(group, items)| Block::Group(group, "", items));
    std::iter::once(Block::Free(tools)).chain(panels).collect()
}
