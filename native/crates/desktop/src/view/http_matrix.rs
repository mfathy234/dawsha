//! The variable matrix: one row for each key, one column for Globals and for each environment.

use crate::app::http::matrix::{build, Cell, MatrixMsg, MatrixState};
use crate::app::http::{HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::{self, http_kit, Ink, Look, Role};
use iced::widget::{column, container, row, Space};
use iced::{Alignment, Element, Length, Padding};

const KEY: f32 = 160.0;
const COLUMN: f32 = 140.0;

fn send(message: MatrixMsg) -> Msg {
    Msg::Http(HttpMsg::Matrix(message))
}

pub(super) fn matrix_page<'a>(
    state: &'a HttpState,
    shown: &'a MatrixState,
    look: &Look,
) -> Element<'a, Msg> {
    let Some(workspace) = state.workspace.as_ref() else {
        return ui::page_fixed(ui::loading(look, "Loading HTTP workspace…"));
    };
    let (columns, rows) = build(workspace);
    let total = rows.len();
    let needle = shown.query.trim().to_lowercase();
    let rows: Vec<_> = rows
        .into_iter()
        .filter(|row| needle.is_empty() || row.key.to_lowercase().contains(&needle))
        .filter(|row| !shown.issues || row.flagged)
        .collect();
    let head = row![
        container(ui::line(
            look,
            Role::SectionTitle,
            Ink::Text,
            "Variable matrix"
        ))
        .width(Length::Fill),
        ui::btn(look, ui::Kind::Ghost, "Editor")
            .size(ui::Size::Sm)
            .on_press(send(MatrixMsg::Open(false))),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    let filters = row![
        ui::field(look, "Filter variables", shown.query.clone())
            .search()
            .compact()
            .width(Length::Fixed(220.0))
            .on_input(|text| send(MatrixMsg::Query(text))),
        http_kit::chips(
            look,
            vec![
                (
                    "All keys".to_owned(),
                    !shown.issues,
                    send(MatrixMsg::Issues(false))
                ),
                (
                    "Missing or differing only".to_owned(),
                    shown.issues,
                    send(MatrixMsg::Issues(true))
                ),
            ]
        ),
        Space::new().width(Length::Fill),
        ui::line(
            look,
            Role::Secondary,
            Ink::Text3,
            format!("{} of {total}", rows.len())
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    let width = KEY + COLUMN * u16::try_from(columns.len()).map_or(1.0, f32::from);
    let cell = |role: Role, ink: Ink, words: String, width: f32| {
        container(http_kit::elided(look, role, ink, None, words))
            .width(Length::Fixed(width))
            .padding(Padding::from([0.0, ui::tokens::SP2]))
            .clip(true)
    };
    let line = |cells: iced::widget::Row<'a, Msg>| {
        http_kit::ruled(
            look,
            container(cells.align_y(Alignment::Center))
                .height(Length::Fixed(28.0))
                .align_y(Alignment::Center),
        )
    };
    let mut titles = row![cell(Role::Caption, Ink::Text3, "Variable".to_owned(), KEY)];
    for name in columns {
        titles = titles.push(cell(Role::Caption, Ink::Text3, name, COLUMN));
    }
    let mut table = column![line(titles)];
    let empty = rows.is_empty();
    for entry in rows {
        let ink = if entry.flagged {
            Ink::Danger
        } else {
            Ink::Text
        };
        let mut cells = row![cell(Role::MonoSm, ink, entry.key, KEY)];
        for value in entry.cells {
            let (words, ink) = match value {
                Cell::Present(value) => (value, Ink::Text),
                Cell::Secret => ("\u{2022}".repeat(8), Ink::Text2),
                Cell::Empty => ("empty".to_owned(), Ink::Text3),
                Cell::Missing => ("missing".to_owned(), Ink::Text3),
                Cell::Disabled(value) if value.is_empty() => ("disabled".to_owned(), Ink::Text3),
                Cell::Disabled(value) => (format!("{value} (disabled)"), Ink::Text3),
            };
            cells = cells.push(cell(Role::MonoSm, ink, words, COLUMN));
        }
        table = table.push(line(cells));
    }
    if empty {
        let words = if total == 0 {
            "No variables yet. Add some in Globals or an environment."
        } else {
            "No variables match this filter."
        };
        table = table.push(
            container(ui::empty_line(look, words)).padding([ui::tokens::SP2, ui::tokens::SP2]),
        );
    }
    let page = column![
        head,
        ui::line(
            look,
            Role::Secondary,
            Ink::Text3,
            "Compare every environment side by side"
        ),
        filters,
        http_kit::scroll_both(table.width(Length::Fixed(width))),
        ui::tc(
            look,
            Role::Caption,
            Ink::Text3,
            "Secret values are never shown here. Globals fill in for an environment that does not define a variable."
        ),
    ]
    .spacing(ui::tokens::SP3);
    container(page)
        .padding([ui::tokens::SP4, ui::tokens::SP5])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
