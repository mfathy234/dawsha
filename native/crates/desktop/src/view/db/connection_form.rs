//! Database view section.

use crate::app::db::DbMsg;
use crate::app::{App, Msg};
use crate::ui::{self, Kind, Look, Role};
use iced::widget::{column, row};
use iced::{Element, Length};

fn db(message: DbMsg) -> Msg {
    Msg::Databases(message)
}

pub(super) fn connection_form<'a>(look: &Look, app: &'a App) -> Element<'a, Msg> {
    let s = &app.db;
    let field = |label: &'static str, value: &'a str, key: &'static str| -> Element<'a, Msg> {
        ui::field(look, "", value)
            .label(label)
            .on_input(move |v| db(DbMsg::Field(key, v)))
            .into()
    };
    let engines = [
        ("sqlite", "SQLite"),
        ("postgres", "PostgreSQL"),
        ("mysql", "MySQL"),
        ("sqlserver", "SQL Server"),
        ("mongodb", "MongoDB"),
    ];
    let engine_picker = ui::segmented(
        look,
        ui::SegStyle::Quiet,
        true,
        engines
            .iter()
            .map(|(value, label)| {
                ui::segment(
                    *label,
                    s.form.engine == *value,
                    db(DbMsg::Field("engine", (*value).into())),
                )
            })
            .collect(),
    );
    let sqlite = s.form.engine == "sqlite";
    let sql_server = s.form.engine == "sqlserver";
    let details_mode = !s.form.connection_string_mode;
    let address_fields: Element<'a, Msg> = if sqlite && details_mode {
        row![
            ui::field(look, "", s.form.file.as_str())
                .label("SQLite file")
                .mono()
                .on_input(|v| db(DbMsg::Field("file", v))),
            ui::btn(look, Kind::Default, "Browse").on_press(db(DbMsg::BrowseFile)),
        ]
        .spacing(ui::tokens::SP2)
        .into()
    } else if details_mode {
        row![
            field("Host", &s.form.host, "host"),
            field("Port", &s.form.port, "port"),
            field("Database", &s.form.database, "database")
        ]
        .spacing(ui::tokens::SP3)
        .into()
    } else {
        iced::widget::Space::new().height(Length::Fixed(0.0)).into()
    };
    let credentials: Element<'a, Msg> = if !sqlite && details_mode {
        row![
            field("Username", &s.form.user, "user"),
            ui::field(look, "", s.form.password.as_str())
                .label("Password")
                .secure()
                .on_input(|v| db(DbMsg::Field("password", v))),
        ]
        .spacing(ui::tokens::SP3)
        .into()
    } else {
        iced::widget::Space::new().height(Length::Fixed(0.0)).into()
    };
    let connection_string: Element<'a, Msg> = if !details_mode {
        ui::field(look, "", s.form.connection_string.as_str())
            .label("Connection string")
            .mono()
            .on_input(|v| db(DbMsg::Field("connection_string", v)))
            .into()
    } else {
        iced::widget::Space::new().height(Length::Fixed(0.0)).into()
    };
    let mut form = column![
        ui::t(
            look,
            Role::Secondary,
            "Passwords and connection strings are encrypted on this computer."
        ),
        ui::btn(look, Kind::Default, "Discover local databases")
            .on_press(db(DbMsg::Discover)),
        row![
            field("Name", &s.form.name, "name"),
            column![ui::t(look, Role::Label, "Engine"), engine_picker].spacing(ui::tokens::SP1)
        ]
        .spacing(ui::tokens::SP3),
        ui::segmented(
            look,
            ui::SegStyle::Quiet,
            false,
            vec![
                ui::segment("Details", details_mode, db(DbMsg::ConnectionMode(false))),
                ui::segment(
                    "Connection string",
                    !details_mode,
                    db(DbMsg::ConnectionMode(true))
                ),
            ],
        ),
        address_fields,
        credentials,
        connection_string,
        row![
            if !sqlite && details_mode {
                ui::check(look, "Use SSL", s.form.ssl, |v| db(DbMsg::Toggle("ssl", v)))
            } else {
                iced::widget::Space::new().width(Length::Fixed(0.0)).into()
            },
            ui::check(look, "Read only", s.form.read_only, |v| db(DbMsg::Toggle(
                "read_only",
                v
            ))),
            if sql_server && details_mode {
                ui::check(
                    look,
                    "Windows authentication (SQL Server)",
                    s.form.auth_windows,
                    |v| db(DbMsg::Toggle("auth_windows", v)),
                )
            } else {
                iced::widget::Space::new().width(Length::Fixed(0.0)).into()
            },
        ]
        .spacing(ui::tokens::SP5),
        row![
            iced::widget::Space::new().width(Length::Fill),
            ui::btn(look, Kind::Default, "Cancel").on_press(db(DbMsg::CloseForm)),
            ui::btn(look, Kind::Default, "Test connection")
                .on_press_maybe((!s.busy).then_some(db(DbMsg::Test))),
            ui::btn(look, Kind::Primary, "Save connection")
                .on_press_maybe((!s.busy).then_some(db(DbMsg::Save))),
        ]
        .spacing(ui::tokens::SP2),
        ui::t(
            look,
            Role::Caption,
            "Read only refuses statements that change data. Turn it off to run writes, each of which asks you to confirm first."
        ),
        if sql_server && s.form.auth_windows && details_mode {
            ui::t(
                look,
                Role::Caption,
                "Windows authentication uses the Windows account and password you enter. Single sign-on with the current session is not available."
            )
        } else {
            ui::t(look, Role::Caption, "")
        },
    ]
    .spacing(ui::tokens::SP3);
    if !s.status.is_empty() {
        form = form.push(ui::t(look, Role::Secondary, s.status.clone()));
    }
    let title = if s.editing_connection {
        "Edit connection"
    } else {
        "New connection"
    };
    column![ui::t(look, Role::DialogTitle, title), form]
        .spacing(ui::tokens::SP3)
        .into()
}
