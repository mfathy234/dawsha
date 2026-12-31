//! Database view section.

use crate::app::db::DbMsg;
use crate::app::{App, Msg};
use crate::ui::{self, Kind, Look, Role};
use iced::widget::{column, container, row};
use iced::{Element, Length};

fn db(message: DbMsg) -> Msg {
    Msg::Databases(message)
}

/// The height left for the fields once the header, the title, the message and the buttons are in.
fn fields_room(window: f32, noted: bool) -> f32 {
    let taken = if noted { 412.0 } else { 380.0 };
    (window - taken).max(120.0)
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
        ("redis", "Redis"),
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
    let redis = s.form.engine == "redis";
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
        .align_y(iced::Alignment::End)
        .into()
    } else if details_mode {
        row![
            field("Host", &s.form.host, "host"),
            field("Port", &s.form.port, "port"),
            field(
                if redis { "Database number" } else { "Database" },
                &s.form.database,
                "database",
            )
        ]
        .spacing(ui::tokens::SP3)
        .into()
    } else {
        iced::widget::Space::new().height(Length::Fixed(0.0)).into()
    };
    let credentials: Element<'a, Msg> = if !sqlite && details_mode {
        row![
            field(
                if redis { "ACL user" } else { "Username" },
                &s.form.user,
                "user"
            ),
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
    let form = column![
        ui::t(
            look,
            Role::Secondary,
            "Passwords and connection strings are encrypted on this computer."
        ),
        ui::btn(look, Kind::Default, "Discover local databases").on_press(db(DbMsg::Discover)),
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
        agents_row(look, app),
    ]
    .spacing(ui::tokens::SP3);
    // The message, the buttons and the notes stay in view; the fields scroll in a short window.
    let mut footer = column![].spacing(ui::tokens::SP3);
    if !s.status.is_empty() {
        footer = footer.push(if s.status == s.status_error {
            ui::callout(look, ui::Severity::Error, s.status.clone(), None)
        } else {
            ui::t(look, Role::Secondary, s.status.clone()).into()
        });
    }
    footer = footer.push(
        row![
            iced::widget::Space::new().width(Length::Fill),
            ui::btn(look, Kind::Default, "Cancel").on_press(db(DbMsg::CloseForm)),
            ui::btn(look, Kind::Default, "Test connection")
                .on_press_maybe((!s.busy).then_some(db(DbMsg::Test))),
            ui::btn(look, Kind::Primary, "Save connection")
                .on_press_maybe((!s.busy).then_some(db(DbMsg::Save))),
        ]
        .spacing(ui::tokens::SP2),
    );
    footer = footer.push(ui::t(
        look,
        Role::Caption,
        "Read only refuses statements that change data. Turn it off to run writes, each of which asks you to confirm first.",
    ));
    if sql_server && s.form.auth_windows && details_mode {
        footer = footer.push(ui::t(
            look,
            Role::Caption,
            "Windows authentication uses the Windows account and password you enter. Single sign-on with the current session is not available.",
        ));
    }
    let title = if s.editing_connection {
        "Edit connection"
    } else {
        "New connection"
    };
    column![
        ui::t(look, Role::DialogTitle, title),
        container(ui::scroll_sized(look, form, Length::Fill, Length::Shrink)).max_height(
            fields_room(app.window.height, sql_server && s.form.auth_windows)
        ),
        footer
    ]
    .spacing(ui::tokens::SP3)
    .into()
}

fn agents_row<'a>(look: &Look, app: &'a App) -> Element<'a, Msg> {
    let form = &app.db.form;
    let choice = ui::segmented(
        look,
        ui::SegStyle::Quiet,
        false,
        vec![
            ui::segment(
                "Off",
                form.agents.is_off(),
                db(DbMsg::Field("agents", "off".into())),
            ),
            ui::segment(
                "Ask first",
                form.agents.is_ask(),
                db(DbMsg::Field("agents", "ask".into())),
            ),
            ui::segment_maybe(
                project_label(form.agents_project.as_deref()),
                form.agents.is_project(),
                form.agents_project
                    .as_ref()
                    .map(|_| db(DbMsg::Field("agents", "project".into()))),
            ),
        ],
    );
    let mut rows = column![
        row![ui::t(look, Role::Label, "Agents"), choice]
            .spacing(ui::tokens::SP3)
            .align_y(iced::Alignment::Center),
        ui::t(look, Role::Caption, agents_caption(app)),
    ]
    .spacing(ui::tokens::SP1);
    // Only a permission that exists can end when the connection moves.
    if form.agents.is_project() || !form.agents_others.is_empty() {
        rows = rows.push(ui::t(
            look,
            Role::Caption,
            "Changing where a connection points makes every project ask again.",
        ));
    }
    rows = grant_chips(look, form.agents_others.iter(), rows);
    rows.into()
}

fn project_label(path: Option<&str>) -> String {
    path.and_then(|path| std::path::Path::new(path).file_name())
        .map_or_else(
            || "Allowed in this project".to_owned(),
            |name| format!("Allowed in {}", name.to_string_lossy()),
        )
}

fn agents_caption(app: &App) -> String {
    let form = &app.db.form;
    let enabled =
        (0..dawsha_cli::db_mcp::TOOLS.len()).any(|tool| app.settings.session_tools.db_tool(tool));
    if !enabled {
        return "Database tools for agents are turned off under MCP.".into();
    }
    if form.agents.is_off() {
        return "Agents cannot see this connection.".into();
    }
    if form.agents.is_ask() {
        return "Agents see its name. You are asked the first time a session reads it.".into();
    }
    let folder = project_label(form.agents_project.as_deref())
        .strip_prefix("Allowed in ")
        .unwrap_or("this project")
        .to_owned();
    format!("Agents working in {folder} read it without asking. They never change data and never see the password or the address.")
}

fn grant_chips<'a>(
    look: &Look,
    grants: impl Iterator<Item = &'a String>,
    mut rows: iced::widget::Column<'a, Msg>,
) -> iced::widget::Column<'a, Msg> {
    let grants: Vec<_> = grants.collect();
    if grants.is_empty() {
        return rows;
    }
    rows = rows.push(ui::t(look, Role::Caption, "Also allowed in"));
    for folder in grants {
        let name = std::path::Path::new(folder).file_name().map_or_else(
            || folder.clone(),
            |name| name.to_string_lossy().into_owned(),
        );
        let chip = ui::chip(look, ui::Tone::Neutral, name)
            .icon(crate::ui::icons::CLOSE_SMALL)
            .on_press(db(DbMsg::Field("agents_forget", folder.clone())));
        rows = rows.push(ui::tip_on(
            look,
            chip,
            format!("Remove access for {folder}"),
        ));
    }
    rows
}
