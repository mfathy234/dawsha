//! The left column: the connection picker, database and schema pickers and the table tree.

use super::db;
use crate::app::db::{Context, DbMenu, DbMsg, DocKind};
use crate::app::{App, Msg};
use crate::ui::tree::{picker, tree_row, TreeRow};
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role};
use iced::widget::{column as stacked, container, row, Space};
use iced::{Element, Length};

/// Most tables the list shows.
const TABLE_LIMIT: usize = 500;

/// The left column, `width` wide.
pub(super) fn column<'a>(look: &Look, app: &'a App, width: f32) -> Element<'a, Msg> {
    let state = &app.db;
    // Names are cut with "…" by length, since a clipped line can lose either end of its text.
    let room = if width < 240.0 { 21 } else { 26 };
    let name = ui::fit_text(state.connection_text("name"), room);
    let mut head = stacked![picker(
        look,
        icons::DATABASE,
        &name,
        db(DbMsg::Menu(Some(DbMenu::Connections)))
    )]
    .spacing(ui::tokens::SP2);
    if state.database_catalogs.len() > 1 {
        head = head.push(picker(
            look,
            icons::DATABASE,
            &state.selected_database,
            db(DbMsg::Menu(Some(DbMenu::Database))),
        ));
    }
    if state.schemas.len() > 1 {
        head = head.push(picker(
            look,
            icons::TABLE,
            &state.schema,
            db(DbMsg::Menu(Some(DbMenu::Schema))),
        ));
    }
    let noun = if state.engine() == "mongodb" {
        "Collections"
    } else {
        "Tables"
    };
    head = head
        .push(
            row![
                ui::t(look, Role::Secondary, noun),
                Space::new().width(Length::Fill),
                ui::icon_btn(
                    look,
                    icons::REFRESH,
                    "Refresh tables",
                    IconSize::Md,
                    false,
                    Some(db(DbMsg::RefreshTables)),
                ),
            ]
            .align_y(iced::Alignment::Center),
        )
        .push(
            ui::field(
                look,
                format!("Filter {}", noun.to_lowercase()),
                state.filter.as_str(),
            )
            .search()
            .compact()
            .on_input(|value| db(DbMsg::Filter(value))),
        );
    container(
        stacked![
            head,
            container(ui::scroll(look, tables(look, app, noun, room))).height(Length::Fill)
        ]
        .spacing(ui::tokens::SP2),
    )
    .padding(ui::tokens::SP2)
    .width(Length::Fixed(width))
    .height(Length::Fill)
    .into()
}

fn tables<'a>(look: &Look, app: &'a App, noun: &str, room: usize) -> Element<'a, Msg> {
    let state = &app.db;
    let noun = noun.to_lowercase();
    if let Some(error) = state.explorer_error.as_ref() {
        return ui::error_block(
            look,
            "The explorer could not be loaded",
            "Check the connection and try again.",
            Some(error.clone()),
            vec![ui::btn(look, Kind::Default, "Retry")
                .on_press(db(DbMsg::RefreshTables))
                .into()],
        );
    }
    if state.tables.is_empty() {
        let text = if state.exploring {
            "Loading…".to_owned()
        } else if state.filter.is_empty() {
            format!("No {noun} found.")
        } else {
            format!("No {noun} match this filter.")
        };
        return ui::empty_line(look, text);
    }
    let shown = state.active_doc().and_then(|doc| match &doc.kind {
        DocKind::Table { schema, table } if *schema == state.schema => Some(table.as_str()),
        _ => None,
    });
    let mut list = stacked![].spacing(1);
    for table in &state.tables {
        let open = state.expanded.contains(&table.name);
        list = list.push(tree_row(
            look,
            TreeRow {
                arrow: Some((open, db(DbMsg::ToggleTable(table.name.clone())))),
                indent: 0.0,
                icon: if table.kind.eq_ignore_ascii_case("view") {
                    icons::READING
                } else {
                    icons::TABLE
                },
                label: ui::fit_text(&table.name, room),
                detail: String::new(),
                selected: shown == Some(table.name.as_str()),
                on_press: Some(db(DbMsg::OpenTable(table.name.clone(), false))),
                on_double: Some(db(DbMsg::OpenTable(table.name.clone(), true))),
                on_right: Some(db(DbMsg::Context(Context::Table(table.name.clone())))),
            },
        ));
        if open {
            list = columns(look, app, &table.name, list);
        }
    }
    if state.tables.len() >= TABLE_LIMIT {
        list = list.push(ui::tc(
            look,
            Role::Caption,
            Ink::Text3,
            "Showing the first 500. Type in the filter to narrow the list.",
        ));
    }
    list.into()
}

fn columns<'a>(
    look: &Look,
    app: &'a App,
    table: &str,
    mut list: iced::widget::Column<'a, Msg>,
) -> iced::widget::Column<'a, Msg> {
    match app.db.table_columns.get(table) {
        None => list.push(ui::empty_line(look, "Loading…")),
        Some(Err(error)) => list.push(ui::tc(look, Role::Caption, Ink::Danger, error.clone())),
        Some(Ok(info)) => {
            for column in &info.columns {
                let key = info.key.contains(&column.name);
                list = list.push(tree_row(
                    look,
                    TreeRow {
                        arrow: None,
                        indent: ui::tokens::SP1,
                        icon: if key { icons::KEY } else { icons::COLUMN },
                        label: column.name.clone(),
                        detail: column.type_name.clone(),
                        selected: false,
                        on_press: None,
                        on_double: None,
                        on_right: None,
                    },
                ));
            }
            list
        }
    }
}
