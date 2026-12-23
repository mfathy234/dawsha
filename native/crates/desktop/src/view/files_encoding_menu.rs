//! The status bar's encoding menu: reopen the open file, or save it, in another encoding.

use crate::app::Msg;
use crate::files_ui::{FilesMsg, FilesState, TabBody};
use crate::theme::Palette;
use crate::ui::{self, Lead, Look};
use iced::widget::{column, container};
use iced::{Element, Length};

const WIDTH: f32 = 270.0;
const HEIGHT: f32 = 420.0;

/// Reopening waits until the file is saved; saving in another encoding needs a whole, writable file.
pub(super) fn encoding_picker(state: &FilesState, p: Palette) -> Option<Element<'static, Msg>> {
    let path = state.active_path()?;
    let document = state.editors.get(path);
    let needs_encoding = state
        .tabs
        .iter()
        .find(|tab| tab.path == path)
        .is_some_and(|tab| matches!(&tab.body, TabBody::Failed(error) if error == crate::files_load::ENCODING_NOTE));
    if document.is_none() && !needs_encoding {
        return None;
    }
    let look = Look::new(p);
    let group = |title, enabled: bool, message: fn(String) -> FilesMsg| {
        let mut items = column![ui::menu_group(&look, title)];
        for choice in crate::file_encoding::CHOICES {
            let current = document.is_some_and(|document| {
                document.encoding == choice.id
                    || (document.encoding == "utf8bom" && choice.id == "utf8")
            });
            items = items.push(ui::menu_item(
                &look,
                Lead::None,
                choice.label,
                None,
                current,
                (enabled && !current).then(|| Msg::Files(message(choice.id.to_string()))),
            ));
        }
        items
    };
    let reopen = document.is_none_or(|document| !document.is_dirty());
    let mut list = column![group(
        "Reopen with encoding",
        reopen,
        FilesMsg::ReopenEncoding
    )];
    if document.is_some_and(|document| !document.read_only && !document.truncated) {
        list = list.push(ui::menu_separator(&look)).push(group(
            "Save with encoding",
            true,
            FilesMsg::SaveEncoding,
        ));
    }
    let list = container(ui::scroll(&look, list)).height(Length::Fixed(HEIGHT));
    Some(ui::menu(&look, WIDTH, vec![list.into()]))
}
