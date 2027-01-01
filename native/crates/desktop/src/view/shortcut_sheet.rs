//! The read-only "Keyboard shortcuts" dialog: every key by area, with a search.

use crate::app::palette::CommandMsg;
use crate::app::{App, Msg};
use crate::commands::{keys_of, palette_label, DEFS};
use crate::shortcut_sheet::{
    build_sheet, filter_sheet, fixed_entries, SheetCommand, SheetEntry, SheetGroup,
};
use crate::shortcuts::{format_shortcut, shown};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};

const WIDTH: f32 = 620.0;
const MAX_HEIGHT: f32 = 640.0;
/// The title, search field, Close button and padding around the list.
const AROUND_LIST: f32 = 190.0;

/// The sheet's groups as the window stands.
pub fn groups(app: &App) -> Vec<SheetGroup> {
    let commands: Vec<SheetCommand> = DEFS
        .iter()
        .map(|def| SheetCommand {
            id: def.id.into(),
            title: def.title.into(),
            shortcut: keys_of(app, def)
                .first()
                .map(|key| shown(&format_shortcut(key))),
        })
        .collect();
    build_sheet(&commands, &fixed_entries(&palette_label(app)))
}

fn entry<'a>(look: &Look, entry: &SheetEntry) -> Element<'a, Msg> {
    let room = WIDTH - 2.0 * ui::tokens::SP6 - ui::palette::keycaps_width(&entry.keys) - 22.0;
    row![
        container(ui::line(
            look,
            Role::Body,
            Ink::Text,
            ui::fit_width(&entry.title, room, Role::Body, None)
        ))
        .width(Length::Fill),
        ui::palette::keycaps(look, &entry.keys),
    ]
    .height(Length::Fixed(ui::tokens::H_MD))
    .align_y(Vertical::Center)
    .into()
}

/// The open sheet over a scrim.
pub(super) fn sheet_layer<'a>(app: &'a App, p: Palette) -> Option<Element<'a, Msg>> {
    let query = app.keyboard.sheet.as_ref()?;
    let look = Look::new(p);
    let found = filter_sheet(&groups(app), query);
    let mut list = column![].spacing(ui::tokens::SP1);
    if found.is_empty() {
        list = list.push(ui::empty_line(&look, "No shortcut matches."));
    }
    for group in &found {
        let label = ui::line(&look, Role::Caption, Ink::Text3, group.label);
        list = list.push(container(label).padding(iced::Padding {
            top: ui::tokens::SP2,
            ..iced::Padding::ZERO
        }));
        for row in &group.entries {
            list = list.push(entry(&look, row));
        }
    }
    let height = (app.window.height - 2.0 * ui::tokens::SP6).min(MAX_HEIGHT);
    let search = ui::field(&look, "Search shortcuts", query.clone())
        .search()
        .on_input(|query| Msg::Commands(CommandMsg::SheetSearch(query)));
    let close =
        ui::btn(&look, Kind::Default, "Close").on_press(Msg::Commands(CommandMsg::CloseSheet));
    let body = column![
        ui::line(&look, Role::DialogTitle, Ink::Text, "Keyboard shortcuts"),
        Element::from(search),
        container(ui::scroll(&look, list)).height(Length::Fixed(height - AROUND_LIST)),
        row![Space::new().width(Length::Fill), close],
    ]
    .spacing(ui::tokens::SP3);
    Some(ui::modal(
        &look,
        Space::new(),
        ui::dialog_card(&look, WIDTH, body),
        Msg::Commands(CommandMsg::CloseSheet),
    ))
}
