//! Knowledge on the MCP page: which projects keep facts and who may read them, which agents get them, and what agents may do.

use super::mcp::{section as heading, switch_card, switches};
use crate::app::knowledge::KnowledgeMsg;
use crate::app::notebook::{Menu, NotebookMsg};
use crate::app::{App, Msg};
use crate::knowledge_settings::PER_SESSION;
use crate::pane::Kind as Agent;
use crate::ui::tokens::{SP1, SP2, SP3};
use crate::ui::{self, icons, Ink, Kind, Lead, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Column};
use iced::{Element, Length, Padding};

/// Projects listed at most.
const PROJECTS_MAX: usize = 40;
const READERS: f32 = 280.0;
const AGENT_NAME: f32 = 150.0;

/// What each tool of `dawsha-knowledge` does, in the order of `knowledge_mcp::TOOLS`.
const TOOLS: [&str; 3] = [
    "Look up the facts of its project",
    "Suggest a fact for you to keep",
    "Say that a fact was checked, or is wrong",
];

fn know(message: KnowledgeMsg) -> Msg {
    Msg::Knowledge(message)
}

fn menu(menu: Option<Menu>) -> Msg {
    Msg::Notebook(NotebookMsg::Menu(menu))
}

/// One project as the rows need it.
struct Project {
    folder: String,
    key: String,
    name: String,
    on: bool,
    count: usize,
}

fn projects(app: &App) -> Vec<Project> {
    let held = &app.knowledge;
    app.settings
        .project_folders()
        .iter()
        .take(PROJECTS_MAX)
        .map(|folder| {
            let key = held.key_of(folder);
            let read = held.view.as_ref().filter(|view| view.key == key);
            let count = match read {
                Some(view) => view.rows.len() + view.bin.len(),
                None => held.counts.get(&key).copied().unwrap_or(0),
            };
            Project {
                name: crate::cli::project_name(app, folder),
                on: app.settings.knowledge.is_on(&key),
                folder: folder.clone(),
                key,
                count,
            }
        })
        .collect()
}

fn facts(count: usize) -> String {
    match count {
        1 => "1 fact".into(),
        count => format!("{count} facts"),
    }
}

fn status(project: &Project) -> String {
    match (project.on, project.count) {
        (true, 0) => "No facts yet".into(),
        (true, count) => facts(count),
        (false, 0) => "Off".into(),
        (false, count) => format!(
            "Off. Its {} stay here. No session reads or adds to them.",
            facts(count)
        ),
    }
}

/// The other projects that may read this one, by name.
fn readers<'a>(app: &App, all: &'a [Project], owner: &Project) -> Vec<&'a Project> {
    all.iter()
        .filter(|other| other.key != owner.key)
        .filter(|other| app.settings.knowledge.may_read(&other.key, &owner.key))
        .collect()
}

fn readers_menu(app: &App, look: &Look, all: &[Project], owner: &Project) -> Element<'static, Msg> {
    let mut rows: Vec<Element<'static, Msg>> = all
        .iter()
        .filter(|other| other.key != owner.key)
        .map(|other| {
            let allowed = app.settings.knowledge.may_read(&other.key, &owner.key);
            let flip = know(KnowledgeMsg::Reader {
                owner: owner.key.clone(),
                reader: other.key.clone(),
                allowed: !allowed,
            });
            ui::menu_item(
                look,
                Lead::None,
                ui::isolate(&other.name),
                None,
                allowed,
                Some(flip),
            )
        })
        .collect();
    rows.push(
        container(ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            "They can only read. They never add or change a fact here.",
        ))
        .padding(Padding::from([SP1, SP2]))
        .into(),
    );
    ui::dropdown_panel(look, READERS, rows)
}

fn readers_button(
    app: &App,
    look: &Look,
    all: &[Project],
    owner: &Project,
) -> Element<'static, Msg> {
    let names: Vec<&str> = readers(app, all, owner)
        .iter()
        .map(|other| other.name.as_str())
        .collect();
    let label = match names.is_empty() {
        true => "May be read by no other project".to_string(),
        false => format!("May be read by {}", ui::fit_text(&names.join(", "), 28)),
    };
    let open = app.notebook.menu == Some(Menu::Readers(owner.folder.clone()));
    let next = (!open).then(|| Menu::Readers(owner.folder.clone()));
    let anchor = ui::btn(look, Kind::Ghost, label)
        .size(Size::Sm)
        .trailing(icons::CHEVRON_DOWN)
        .on_press(menu(next));
    ui::dropdown(
        anchor,
        open.then(|| readers_menu(app, look, all, owner)),
        menu(None),
    )
}

fn project_row(
    app: &App,
    look: &Look,
    all: &[Project],
    project: &Project,
) -> Element<'static, Msg> {
    let words = column![
        ui::tc(look, Role::Body, Ink::Text, ui::isolate(&project.name)),
        ui::tc(look, Role::Secondary, Ink::Text3, status(project)),
    ]
    .width(Length::Fill);
    let face = crate::view::sidebar::folder_face(app, &project.folder);
    let badge = ui::project_face(look, &face, ui::tokens::H_XS, 1.0);
    let mut line = row![badge, words].spacing(SP2).align_y(Vertical::Center);
    if all.len() > 1 && project.on {
        line = line.push(readers_button(app, look, all, project));
    }
    if project.count > 0 {
        let forget = Msg::Notebook(NotebookMsg::ForgetFacts(project.folder.clone()));
        line = line.push(
            ui::btn(look, Kind::Ghost, "Delete its knowledge")
                .size(Size::Sm)
                .on_press(forget),
        );
    }
    let folder = project.folder.clone();
    line.push(
        container(ui::toggle(look, project.on, move |on| {
            know(KnowledgeMsg::Enabled(folder.clone(), on))
        }))
        .padding(Padding::ZERO.left(SP1)),
    )
    .into()
}

fn projects_card(app: &App, look: &Look) -> Element<'static, Msg> {
    let all = projects(app);
    let rows: Vec<Element<'static, Msg>> = match all.is_empty() {
        true => vec![ui::empty_line(
            look,
            "Add a project and its knowledge shows here.",
        )],
        false => all
            .iter()
            .map(|project| project_row(app, look, &all, project))
            .collect(),
    };
    let words = switches(
        look,
        "Projects",
        "",
        "Each project keeps its own facts. Another project reads them only when you allow it here.",
        rows,
    );
    switch_card(look, icons::FOLDER, words)
}

/// A named row; `agent` puts the agent's mark before the name.
fn agent_row(
    app: &App,
    look: &Look,
    (agent, name): (Option<Agent>, &'static str),
    about: &'static str,
    end: Element<'static, Msg>,
) -> Element<'static, Msg> {
    let mut lead = row![].spacing(SP2).align_y(Vertical::Center);
    if let Some(agent) = agent {
        let theme = app.settings.theme;
        lead = lead.push(crate::view::home_marks::agent_mark(look, agent, theme));
    }
    row![
        lead.push(ui::tc(look, Role::Body, Ink::Text, name))
            .width(Length::Fixed(AGENT_NAME)),
        ui::tc(look, Role::Body, Ink::Text2, about).width(Length::Fill),
        end,
    ]
    .spacing(SP2)
    .align_y(Vertical::Center)
    .into()
}

fn tool_line(
    look: &Look,
    id: &'static str,
    about: &'static str,
    end: Element<'static, Msg>,
) -> Element<'static, Msg> {
    row![
        ui::tc(look, Role::Mono, Ink::Text, id).width(Length::Fixed(AGENT_NAME)),
        ui::tc(look, Role::Body, Ink::Text2, about).width(Length::Fill),
        end,
    ]
    .spacing(SP2)
    .align_y(Vertical::Center)
    .into()
}

fn agents_card(app: &App, look: &Look) -> Element<'static, Msg> {
    let held = &app.settings.knowledge;
    let switch = |agent: Agent, on: bool| {
        ui::toggle(look, on, move |on| know(KnowledgeMsg::AgentOn(agent, on)))
    };
    let rows = vec![
        agent_row(
            app,
            look,
            (Some(Agent::Claude), "Claude Code"),
            "Starts with the marked facts and has the tools",
            switch(Agent::Claude, held.claude),
        ),
        agent_row(
            app,
            look,
            (Some(Agent::Codex), "Codex"),
            "Starts with the marked facts and has the tools",
            switch(Agent::Codex, held.codex),
        ),
        agent_row(
            app,
            look,
            (Some(Agent::Antigravity), "Antigravity"),
            "Its sessions do not get the facts in this version",
            ui::line(look, Role::Body, Ink::Text3, "Not yet").into(),
        ),
    ];
    let words = switches(
        look,
        "Agents",
        "",
        "Turning one off stops its next sessions from reading or suggesting facts.",
        rows,
    );
    switch_card(look, icons::TOOL_AGENT, words)
}

fn tools_card(app: &App, look: &Look) -> Element<'static, Msg> {
    let mut rows: Vec<Element<'static, Msg>> = dawsha_cli::knowledge_mcp::TOOLS
        .iter()
        .zip(TOOLS)
        .enumerate()
        .map(|(tool, (id, about))| {
            let on = app.settings.session_tools.knowledge_tool(tool);
            let switch = ui::toggle(look, on, move |on| know(KnowledgeMsg::Tool(tool, on)));
            tool_line(look, id, about, switch)
        })
        .collect();
    rows.push(agent_row(
        app,
        look,
        (None, "At the start"),
        "Give each new session the facts you marked for it",
        ui::toggle(look, app.settings.knowledge.give_at_start, |on| {
            know(KnowledgeMsg::GiveAtStart(on))
        }),
    ));
    let most = app.settings.knowledge.per_session;
    let choices = PER_SESSION
        .into_iter()
        .map(|choice| {
            let label = match choice {
                0 => "No limit".to_string(),
                _ => choice.to_string(),
            };
            ui::segment(
                label,
                choice == most,
                know(KnowledgeMsg::PerSession(choice)),
            )
        })
        .collect();
    rows.push(agent_row(
        app,
        look,
        (None, "Each session"),
        "How many facts it may suggest. At most 30 wait for you at once",
        ui::segmented(look, ui::SegStyle::Quiet, true, choices),
    ));
    let words = switches(
        look,
        "What agents may do",
        "dawsha-knowledge",
        "An agent never keeps a fact by itself: what it suggests waits for you.",
        rows,
    );
    switch_card(look, icons::READING, words)
}

pub(super) fn section(app: &App, look: &Look) -> Column<'static, Msg> {
    column![
        section_head(look),
        column![
            projects_card(app, look),
            agents_card(app, look),
            tools_card(app, look),
        ]
        .spacing(SP2)
    ]
    .spacing(SP3)
}

fn section_head(look: &Look) -> Column<'static, Msg> {
    heading(
        look,
        "Knowledge",
        crate::system_words::on("Short facts about each project, shared by every session of it. Agents suggest, you keep. Nothing leaves this PC.", "Short facts about each project, shared by every session of it. Agents suggest, you keep. Nothing leaves this Mac."),
    )
}
