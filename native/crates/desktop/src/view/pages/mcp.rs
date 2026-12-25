//! The MCP page: the servers Dawsha gives the agents it starts, each with its switch and its tools, then the agents' own.

use crate::app::db::Refused;
use crate::app::knowledge::KnowledgeMsg;
use crate::app::session_tools::SessionToolMsg;
use crate::app::settings_screen::{HttpSetting, SettingsMsg};
use crate::app::AgentMsg;
use crate::app::{App, Msg};
use crate::settings::DbGrant;
use crate::theme::Palette;
use crate::ui::tokens::{SP1, SP2, SP3, SP4, SP5, SP7, SP8};
use crate::ui::{self, icons, Ink, Kind, Look, Role, Size, Tone};
use crate::view::{mcp, stops::Stops};
use dawsha_http::agent::AgentAccess;
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Column};
use iced::{Element, Length, Padding};

const LIST: f32 = 1050.0;
const ICON: f32 = 16.0;

/// One of Dawsha's own servers.
struct Own {
    icon: icons::Icon,
    title: &'static str,
    name: &'static str,
    about: &'static str,
    tools: &'static [&'static str],
}

const MISSIONS: Own = Own {
    icon: icons::NAV_MISSIONS,
    title: "Missions",
    name: "dawsha-missions",
    about: "List missions, read how one is going, and save a new one as a draft for you to start.",
    tools: &["missions_list", "missions_status", "missions_draft"],
};
const HTTP: Own = Own {
    icon: icons::NAV_HTTP,
    title: "HTTP",
    name: "dawsha-http",
    about: "Send and run your saved requests and collections, and start a mock server.",
    tools: &[
        "http_list",
        "http_envs",
        "http_run_request",
        "http_send",
        "http_last_response",
        "http_run_collection",
        "http_mock",
    ],
};
const PLAN: Own = Own {
    icon: icons::TOOL_TODO,
    title: "Plan and to-dos",
    name: "dawsha-plan",
    about: "Keep the Plan tab of its own session, and add to or tick your to-dos on Home.",
    tools: &[
        "plan_get",
        "plan_set",
        "plan_step",
        "todos_list",
        "todos_add",
        "todos_check",
    ],
};
const CHECKS: Own = Own {
    icon: icons::CHECK,
    title: "Checks",
    name: "dawsha-checks",
    about: "Run the checks you picked for its project and read the results. It cannot run anything else.",
    tools: &["checks_get", "checks_run"],
};

pub(super) fn page(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let head = ui::page_head(
        &look,
        "MCP",
        "The tools your agents can use inside Dawsha, and the servers they bring themselves.",
        Vec::new(),
    );
    let own = column![
        section(&look, "From Dawsha", "Claude Code and Codex sessions get these when they start. Turning one off stops it at once."),
        column![
            card(&look, &MISSIONS, missions_switch(app, &look)),
            card(&look, &HTTP, http_access(app, &look)),
            card(&look, &PLAN, plan_switch(app, &look)),
            card(&look, &CHECKS, checks_switch(app, &look)),
            super::mcp_orchestrator::card(app, &look),
            notes_card(app, &look),
            db_card(app, &look),
            knowledge_card(app, &look),
        ]
        .spacing(SP2)
    ]
    .spacing(SP3);
    let stops = Stops::new(None);
    let others = column![
        section(
            &look,
            "From your agents",
            "Read from the settings of Claude Code and Codex."
        ),
        mcp::mcp_body(app, p, &stops)
    ]
    .spacing(SP3);
    let body = container(column![own, others].spacing(SP7))
        .max_width(LIST + 2.0 * SP7)
        .padding(Padding {
            top: SP5,
            right: SP7,
            bottom: SP8,
            left: SP7,
        });
    ui::scroll(&look, column![head, body])
}

fn section(look: &Look, title: &'static str, hint: &'static str) -> Column<'static, Msg> {
    column![
        ui::tc(look, Role::DialogTitle, Ink::Text, title),
        ui::tc(look, Role::Secondary, Ink::Text2, hint)
    ]
    .spacing(SP1)
}

fn missions_switch(app: &App, look: &Look) -> Element<'static, Msg> {
    ui::toggle(look, app.settings.mission_agent_access, |on| {
        Msg::Agent(AgentMsg::MissionAccess(on))
    })
}

fn plan_switch(app: &App, look: &Look) -> Element<'static, Msg> {
    ui::toggle(look, app.settings.session_tools.plan, |on| {
        Msg::SessionTools(SessionToolMsg::PlanAccess(on))
    })
}

fn checks_switch(app: &App, look: &Look) -> Element<'static, Msg> {
    ui::toggle(look, app.settings.session_tools.checks, |on| {
        Msg::SessionTools(SessionToolMsg::ChecksAccess(on))
    })
}

fn http_access(app: &App, look: &Look) -> Element<'static, Msg> {
    let current = app.settings.http.access;
    let items = [
        (AgentAccess::Off, "Off"),
        (AgentAccess::AskWrites, "Ask for writes"),
        (AgentAccess::AskAll, "Always ask"),
        (AgentAccess::NeverAsk, "Never ask"),
    ]
    .into_iter()
    .map(|(access, label)| {
        let choose = Msg::SettingsScreen(SettingsMsg::Http(HttpSetting::Access(access)));
        ui::segment(label, access == current, choose)
    })
    .collect();
    ui::segmented(look, ui::SegStyle::Quiet, true, items)
}

/// What each tool of `dawsha-notes` does, in the order of `notes_mcp::TOOLS`.
const NOTE_TOOLS: [&str; 5] = [
    "Read the notes and tasks of its project",
    "Add one, marked with the name of the agent",
    "Change the text",
    "Check a task off",
    "Link one to a session or a task",
];
const TOOL_NAME: f32 = 126.0;

/// The notes server, each tool with its own switch.
fn notes_card(app: &App, look: &Look) -> Element<'static, Msg> {
    let rows = dawsha_cli::notes_mcp::TOOLS
        .iter()
        .zip(NOTE_TOOLS)
        .enumerate()
        .map(|(tool, (id, about))| {
            let on = app.settings.session_tools.note_tool(tool);
            let switch = ui::toggle(look, on, move |on| {
                Msg::SessionTools(SessionToolMsg::NotesAccess(tool, on))
            });
            tool_row(look, id, about, switch)
        })
        .collect();
    let words = switches(
        look,
        "Notes",
        "dawsha-notes",
        "Your notes and tasks, for every session. Agents cannot delete, and never see what you keep to yourself.",
        rows,
    );
    switch_card(look, icons::NAV_NOTES, words)
}

/// What each tool of `dawsha-knowledge` does, in the order of `knowledge_mcp::TOOLS`.
const KNOWLEDGE_TOOLS: [&str; 3] = [
    "Look up this project's facts",
    "Suggest a fact for you to keep",
    "Report a fact as right or wrong",
];

fn knowledge_card(app: &App, look: &Look) -> Element<'static, Msg> {
    let rows = dawsha_cli::knowledge_mcp::TOOLS
        .iter()
        .zip(KNOWLEDGE_TOOLS)
        .enumerate()
        .map(|(tool, (id, about))| {
            let on = app.settings.session_tools.knowledge_tool(tool);
            let switch = ui::toggle(look, on, move |on| {
                Msg::Knowledge(KnowledgeMsg::Tool(tool, on))
            });
            tool_row(look, id, about, switch)
        })
        .collect();
    let words = switches(
        look,
        "Knowledge",
        "dawsha-knowledge",
        "Short facts about each project, shared by every session. Agents suggest; you keep.",
        rows,
    );
    switch_card(look, icons::NAV_NOTES, words)
}

/// What each tool of `dawsha-db` does, in the order of `db_mcp::TOOLS`.
const DB_TOOLS: [&str; 7] = [
    "List your saved connections by name",
    "List the tables of a connection",
    "Read the columns and keys of a table",
    "Open a table in the database pane",
    "Put a query in the pane without running it",
    "Run a query that reads; one that may write waits for you",
    "Read what became of its query",
];

/// The database server, its tools and the connections it may always read.
fn db_card(app: &App, look: &Look) -> Element<'static, Msg> {
    let rows = dawsha_cli::db_mcp::TOOLS
        .iter()
        .zip(DB_TOOLS)
        .enumerate()
        .map(|(tool, (id, about))| {
            let on = app.settings.session_tools.db_tool(tool);
            let switch = ui::toggle(look, on, move |on| {
                Msg::SessionTools(SessionToolMsg::DbAccess(tool, on))
            });
            tool_row(look, id, about, switch)
        })
        .chain(
            app.settings
                .db_grants
                .iter()
                .map(|grant| permission(app, look, grant)),
        )
        .chain(
            app.db
                .agents
                .refused()
                .into_iter()
                .map(|refused| refusal(app, look, refused)),
        )
        .collect();
    let words = switches(
        look,
        "Databases",
        "dawsha-db",
        "Your saved connections, in the database pane. You are asked before a session first reads one, and agents never change data.",
        rows,
    );
    switch_card(look, icons::DATABASE, words)
}

/// One "Always in this project" permission, with a way to take it back.
fn permission(app: &App, look: &Look, grant: &DbGrant) -> Element<'static, Msg> {
    let folder = std::path::Path::new(&grant.project)
        .file_name()
        .map_or_else(
            || grant.project.clone(),
            |name| name.to_string_lossy().into_owned(),
        );
    let name = ui::fit_text(&grant.name, 30);
    let asking = app.session_tools.forgetting.as_ref() == Some(grant);
    let line = if asking {
        format!("Agents in {folder} will be asked again before reading {name}.")
    } else {
        format!("{name} is always read by agents in {folder}.")
    };
    let permission_button = |kind, label: String, message| {
        ui::btn(look, kind, label)
            .size(Size::Sm)
            .on_press(Msg::SessionTools(message))
    };
    let buttons = if asking {
        row![
            permission_button(
                Kind::Default,
                "Keep".into(),
                SessionToolMsg::DbForgetAsk(None)
            ),
            permission_button(
                Kind::Danger,
                format!("Remove {name} access"),
                SessionToolMsg::DbForget(grant.clone())
            ),
        ]
    } else {
        row![permission_button(
            Kind::Ghost,
            format!("Remove {name}"),
            SessionToolMsg::DbForgetAsk(Some(grant.clone()))
        )]
    };
    row![
        ui::tc(look, Role::Body, Ink::Text2, line).width(Length::Fill),
        buttons.spacing(SP2),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center)
    .into()
}

/// One session refused a connection with "Don't allow", with a way to let it ask again.
fn refusal(app: &App, look: &Look, refused: Refused) -> Element<'static, Msg> {
    let pane = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == refused.session);
    let session = pane.map_or_else(
        || "a session".to_string(),
        |pane| ui::fit_text(&app.shown_name(pane), 30),
    );
    let name = ui::fit_text(&refused.name, 30);
    let again = ui::btn(look, Kind::Ghost, format!("Let it ask for {name} again"))
        .size(Size::Sm)
        .on_press(Msg::SessionTools(SessionToolMsg::DbAskAgain(
            refused.session,
            refused.connection,
        )));
    row![
        ui::tc(
            look,
            Role::Body,
            Ink::Text2,
            format!("{session} was not allowed to read {name}.")
        )
        .width(Length::Fill),
        again,
    ]
    .spacing(SP2)
    .align_y(Vertical::Center)
    .into()
}

fn tool_row(
    look: &Look,
    id: &'static str,
    about: &'static str,
    switch: Element<'static, Msg>,
) -> Element<'static, Msg> {
    row![
        ui::tc(look, Role::Mono, Ink::Text, id).width(Length::Fixed(TOOL_NAME)),
        ui::tc(look, Role::Body, Ink::Text2, about).width(Length::Fill),
        switch,
    ]
    .spacing(SP2)
    .align_y(Vertical::Center)
    .into()
}

/// A server's name, what it is for and a ruled list under it.
fn switches(
    look: &Look,
    title: &'static str,
    server: &'static str,
    about: &'static str,
    rows: Vec<Element<'static, Msg>>,
) -> Column<'static, Msg> {
    let name = row![
        ui::tc(look, Role::CardTitle, Ink::Text, title),
        ui::tc(look, Role::Mono, Ink::Text3, server),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    let words = column![name, ui::tc(look, Role::Body, Ink::Text2, about)]
        .spacing(SP1)
        .width(Length::Fill);
    rows.into_iter().fold(words, |words, entry| {
        words
            .push(container(ui::rule(look)).padding(Padding::ZERO.top(SP2)))
            .push(entry)
    })
}

fn switch_card(
    look: &Look,
    icon: icons::Icon,
    words: Column<'static, Msg>,
) -> Element<'static, Msg> {
    ui::flat_card(
        look,
        row![ui::icon_sized(icon, ICON, look.p.text2), words].spacing(SP4),
    )
    .width(Length::Fill)
    .into()
}

fn card(look: &Look, own: &Own, access: Element<'static, Msg>) -> Element<'static, Msg> {
    let name = row![
        ui::tc(look, Role::CardTitle, Ink::Text, own.title),
        ui::tc(look, Role::Mono, Ink::Text3, own.name),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    let tools = own
        .tools
        .iter()
        .fold(row![].spacing(SP1), |line, tool| {
            line.push(ui::chip(look, Tone::Neutral, *tool))
        })
        .wrap()
        .vertical_spacing(SP1);
    let words = column![
        name,
        ui::tc(look, Role::Body, Ink::Text2, own.about),
        container(tools).padding(Padding::ZERO.top(SP1)),
    ]
    .spacing(SP1)
    .width(Length::Fill);
    ui::flat_card(
        look,
        row![ui::icon_sized(own.icon, ICON, look.p.text2), words, access]
            .spacing(SP4)
            .align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .into()
}
