//! The tree row that can be dragged.

use super::Tree;
use crate::app::http::tree_ops::TreeMsg;
use crate::app::http::HttpMsg;
use crate::app::Msg;
use crate::ui::http_kit;
use iced::Element;

impl<'a> Tree<'a, '_> {
    /// A row that opens on release and can be dragged onto another one.
    pub(super) fn draggable(
        &self,
        collection_id: &str,
        id: &str,
        content: Element<'a, Msg>,
        selected: bool,
        indent: f32,
    ) -> Element<'a, Msg> {
        let key = format!("tree:{id}");
        let hovered = self.state.hovered_key_value.as_deref() == Some(key.as_str());
        let of = || (collection_id.to_owned(), id.to_owned());
        let (collection, item) = of();
        let (over, target) = of();
        http_kit::drag_row(
            self.look,
            content,
            selected,
            hovered,
            indent,
            Msg::Http(HttpMsg::Tree(TreeMsg::Press(collection, item))),
            Msg::Http(HttpMsg::Tree(TreeMsg::Release(over, target))),
        )
    }
}
