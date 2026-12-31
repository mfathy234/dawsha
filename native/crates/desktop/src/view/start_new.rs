//! The New session dialog: the projects on the left, the agents on the right.

use super::home_marks::agent_mark;
use super::top_bar::limits;
use crate::app::start_chat::version_name;
use crate::app::start_flow::StartMsg;
use crate::app::start_new::{agent_of, matches, NewDialog, NewMsg, AGENTS, SEARCH_ID};
use crate::app::{App, Msg};
use crate::frame::project::Project;
use crate::pane::Kind;
use crate::theme::Palette;
use crate::ui::start_kit::{choice_card, dialog_shell, inset};
use crate::ui::tokens::{ICON_MD, SP1, SP2, SP3, SP4, TOP_BAR};
use crate::ui::{self, icons, IconSize, Ink, Look, Role, SegStyle, Size};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, mouse_area, opaque, row, stack, Id, Space};
use iced::{Element, Length, Padding};

const WIDTH: f32 = 720.0;
const PROJECTS: f32 = 382.0;
/// What the right column leaves inside its padding.
const AGENT_ROOM: f32 = WIDTH - PROJECTS - 2.0 * SP4 - 4.0;
const LIST_HEIGHT: f32 = 312.0;

fn act(message: NewMsg) -> Msg {
    Msg::StartUi(StartMsg::New(message))
}

/// `text` cut at its start so that it fits `width`.
fn fit_end(text: &str, width: f32, role: Role) -> String {
    let font = Some(ui::fonts::mono());
    if ui::text_width(text, role, font) <= width {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    (1..chars.len())
        .map(|from| format!("…{}", chars[from..].iter().collect::<String>()))
        .find(|cut| ui::text_width(cut, role, font) <= width)
        .unwrap_or_else(|| "…".into())
}

fn project_row<'a>(
    app: &App,
    look: &Look,
    dialog: &NewDialog,
    project: &Project,
    at: usize,
) -> Element<'a, Msg> {
    let agent = agent_of(dialog, project);
    let path_room = PROJECTS - 200.0;
    let words = column![
        ui::line(
            look,
            Role::Label,
            Ink::Text,
            ui::fit_width(&project.name, path_room, Role::Label, None)
        ),
        ui::line(
            look,
            Role::MonoSm,
            Ink::Text3,
            fit_end(&project.folder, path_room, Role::MonoSm)
        ),
    ];
    let content = row![
        super::sidebar::picture(app, &project.folder, ui::tokens::ICON_XL)
            .unwrap_or_else(|| ui::icon_ink(look, icons::FOLDER, ICON_MD, Ink::Text3)),
        words.width(Length::Fill),
        agent_mark(look, agent, app.settings.theme),
        ui::line(look, Role::Secondary, Ink::Text3, agent.label()),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    let row = choice_card(
        look,
        content,
        dialog.selected == at,
        true,
        Some(act(NewMsg::Start(at))),
    );
    mouse_area(row).on_enter(act(NewMsg::Hover(at))).into()
}

fn projects<'a>(
    app: &App,
    look: &Look,
    dialog: &NewDialog,
    listed: &[Project],
) -> Element<'a, Msg> {
    let mut list = column![].spacing(SP1);
    for (at, project) in listed.iter().enumerate() {
        list = list.push(project_row(app, look, dialog, project, at));
    }
    let body: Element<'a, Msg> = if !listed.is_empty() {
        ui::scroll_fit(look, list, LIST_HEIGHT)
    } else if dialog.query.trim().is_empty() {
        column![
            ui::t(look, Role::Secondary, "No projects yet."),
            ui::btn(look, ui::Kind::Ghost, "Add a project")
                .size(Size::Sm)
                .on_press(act(NewMsg::AddProject)),
        ]
        .spacing(SP2)
        .into()
    } else {
        ui::t(look, Role::Secondary, "No project matches.").into()
    };
    column![ui::t(look, Role::Secondary, "Project"), body]
        .spacing(SP2)
        .into()
}

fn version(app: &App, kind: Kind) -> String {
    let row = app
        .agent_versions
        .rows
        .iter()
        .find(|row| row.name == version_name(kind));
    match row {
        Some(row) => match &row.installed {
            Some(version) => format!("v{version}"),
            None => "Not installed".into(),
        },
        None if app.agent_versions.checking => "…".into(),
        None => String::new(),
    }
}

fn agent_card<'a>(
    app: &App,
    look: &Look,
    kind: Kind,
    chosen: bool,
    account: Option<&str>,
) -> Element<'a, Msg> {
    let head = row![
        agent_mark(look, kind, app.settings.theme),
        container(ui::line(look, Role::Label, Ink::Text, kind.label())).width(Length::Fill),
        ui::line(look, Role::MonoSm, Ink::Text3, version(app, kind)),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    let mut card = column![head].spacing(SP2);
    let usage = limits::usage_on(app, account);
    if let Some(usage) = usage.into_iter().find(|u| u.agent == kind) {
        let mut gauges = row![].spacing(SP3).align_y(Vertical::Center);
        for window in &usage.windows {
            let name = if window.name.contains('5') {
                "5h"
            } else {
                "week"
            };
            gauges = gauges.push(
                row![
                    ui::line(look, Role::Secondary, Ink::Text3, name),
                    ui::charge(look, f64::from(window.percent)),
                    ui::line(
                        look,
                        Role::Secondary,
                        Ink::Text3,
                        format!("{}%", window.percent)
                    ),
                ]
                .spacing(SP1)
                .align_y(Vertical::Center),
            );
        }
        card = card.push(gauges);
    }
    choice_card(look, card, chosen, false, Some(act(NewMsg::Agent(kind)))).into()
}

fn agents<'a>(
    app: &App,
    look: &Look,
    dialog: &NewDialog,
    project: Option<&Project>,
) -> Element<'a, Msg> {
    let picked = project.map_or(Kind::Claude, |project| agent_of(dialog, project));
    let mut list = column![ui::t(look, Role::Secondary, "Agent")].spacing(SP2);
    for kind in AGENTS {
        list = list.push(agent_card(
            app,
            look,
            kind,
            kind == picked,
            dialog.account.as_deref(),
        ));
    }
    let chat = dialog
        .chat
        .unwrap_or_else(|| app.settings.more.chat_views.chat(picked));
    let open_as = row![
        container(ui::line(look, Role::Secondary, Ink::Text3, "Open as")).width(Length::Fill),
        ui::segmented(
            look,
            SegStyle::Quiet,
            true,
            vec![
                ui::segment("Terminal", !chat, act(NewMsg::Chat(false))),
                ui::segment("Chat", chat, act(NewMsg::Chat(true))),
            ],
        ),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    list = list.push(open_as);
    if picked == Kind::Claude {
        let chosen = dialog.account.as_deref();
        list = list.push(super::own_account::field(
            app,
            look,
            chosen,
            AGENT_ROOM,
            |id| act(NewMsg::Account(id)),
        ));
    }
    if app.settings.full_access.on(picked) {
        list = list.push(ui::callout(
            look,
            ui::Severity::Warning,
            format!(
                "Full access is on in Settings: {} starts without approval prompts.",
                picked.label()
            ),
            None,
        ));
    }
    list.into()
}

fn race_picker<'a>(
    app: &App,
    look: &Look,
    dialog: &NewDialog,
    at: usize,
    model: bool,
) -> Element<'a, Msg> {
    let Some(slot) = dialog.race_agents.get(at) else {
        return Space::new().into();
    };
    let selected = if model {
        slot.model
            .as_ref()
            .map(crate::model_list::short_name)
            .unwrap_or_else(|| "Default model".into())
    } else {
        slot.kind.label().to_string()
    };
    let open = dialog.race_menu == Some((at, model));
    let choices: Vec<(
        String,
        Option<crate::pane::Kind>,
        Option<dawsha_models::Model>,
    )> = if model {
        let maker = crate::model_list::maker_of(slot.kind, false);
        let mut choices = vec![("Default model".into(), None, None)];
        choices.extend(
            crate::model_list::shown(&app.models.now(), "")
                .into_iter()
                .filter(|entry| entry.maker == maker)
                .map(|entry| (crate::model_list::short_name(&entry), None, Some(entry))),
        );
        choices
    } else {
        crate::app::start_new::AGENTS
            .into_iter()
            .filter(|kind| crate::app::start_chat::installed(app, *kind))
            .map(|kind| (kind.label().into(), Some(kind), None))
            .collect()
    };
    let items = choices
        .into_iter()
        .map(|(label, kind, choice)| {
            let message = if model {
                act(NewMsg::RaceModel(at, choice))
            } else {
                act(NewMsg::RaceAgent(at, kind.unwrap_or(slot.kind)))
            };
            ui::menu_item(look, ui::Lead::None, label, None, false, Some(message)).into()
        })
        .collect();
    let menu = open.then(|| ui::dropdown_panel(look, AGENT_ROOM, items));
    let anchor = ui::btn(look, ui::Kind::Default, selected)
        .trailing(icons::CHEVRON_DOWN)
        .on_press(act(NewMsg::RaceMenu(if open {
            None
        } else {
            Some((at, model))
        })));
    ui::dropdown(anchor, menu, act(NewMsg::RaceMenu(None)))
}

fn race_form<'a>(app: &App, look: &Look, dialog: &NewDialog) -> Element<'a, Msg> {
    let back = row![
        ui::icon_btn(
            look,
            icons::ARROW_LEFT,
            "Back",
            IconSize::Sm,
            false,
            Some(act(NewMsg::RaceForm(false))),
        ),
        ui::line(look, Role::Label, Ink::Text, "One task, several agents"),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    let mut rows = column![].spacing(SP2);
    for at in 0..dialog.race_agents.len() {
        let mut line = row![
            race_picker(app, look, dialog, at, false),
            race_picker(app, look, dialog, at, true),
        ]
        .spacing(SP1)
        .align_y(Vertical::Center);
        if dialog.race_agents.len() == 3 {
            line = line.push(ui::icon_btn(
                look,
                icons::CLOSE,
                "Remove agent",
                IconSize::Sm,
                false,
                Some(act(NewMsg::RaceRemove(at))),
            ));
        }
        rows = rows.push(line);
    }
    let mut form = column![
        back,
        ui::t(look, Role::Secondary, "Task"),
        ui::note_box(look, &dialog.race_task, "What should they do?", 88.0, |action| {
            act(NewMsg::RaceTask(action))
        }),
        ui::t(look, Role::Secondary, "Agents"),
        rows,
        ui::line(
            look,
            Role::Caption,
            Ink::Text3,
            "Each works in its own copy of the project, from the same commit. It uses your limits once for each.",
        ),
    ]
    .spacing(SP2);
    if dialog.race_agents.len() < 3 {
        form = form.push(
            ui::btn(look, ui::Kind::Ghost, "Add another")
                .size(Size::Sm)
                .on_press(act(NewMsg::RaceAdd)),
        );
    }
    if let Some(error) = &dialog.race_error {
        form = form.push(ui::callout(look, ui::Severity::Error, error.clone(), None));
    }
    let label = if dialog.race_busy {
        "Making the copies...".to_string()
    } else {
        format!("Start {} agents", dialog.race_agents.len())
    };
    form = form.push(
        ui::btn(look, ui::Kind::Primary, label).on_press_maybe(
            (!dialog.race_busy && !dialog.race_task.text().trim().is_empty())
                .then_some(act(NewMsg::RaceStart)),
        ),
    );
    ui::scroll_fit(look, form, LIST_HEIGHT)
}

fn suggestion<'a>(
    look: &Look,
    dialog: &NewDialog,
    project: Option<&Project>,
) -> Option<Element<'a, Msg>> {
    let (id, files) = dialog.suggestion.as_ref()?;
    if files.is_empty() || project.is_none_or(|project| project.id != *id) {
        return None;
    }
    let mut names = files.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
    if files.len() > 3 {
        names.push_str(", …");
    }
    let plural = if files.len() == 1 { "" } else { "s" };
    let title = format!(
        "Copy {} local file{plural} into new worktrees?",
        files.len()
    );
    let mut body = column![
        ui::t(look, Role::Label, title),
        ui::line(look, Role::MonoSm, Ink::Text2, ui::fit_text(&names, 80)),
        row![
            ui::btn(look, ui::Kind::Default, "Save as .worktreeinclude")
                .size(Size::Sm)
                .on_press(act(NewMsg::SaveSuggestion)),
            ui::btn(look, ui::Kind::Ghost, "Not now")
                .size(Size::Sm)
                .on_press(act(NewMsg::DismissSuggestion)),
        ]
        .spacing(SP2),
    ]
    .spacing(SP2);
    if let Some(problem) = &dialog.problem {
        body = body.push(ui::callout(
            look,
            ui::Severity::Error,
            problem.clone(),
            None,
        ));
    }
    Some(inset(look, body))
}

fn head<'a>(look: &Look, dialog: &NewDialog) -> Element<'a, Msg> {
    let tabs = ui::segmented(
        look,
        SegStyle::Quiet,
        true,
        vec![
            ui::segment("New", true, act(NewMsg::Hover(dialog.selected))).lead(icons::PLUS),
            ui::segment("Resume", false, act(NewMsg::Resume)).lead(icons::HISTORY),
        ],
    );
    let top = row![
        tabs,
        Space::new().width(Length::Fill),
        ui::palette::keycaps(look, "Ctrl+R"),
        ui::line(look, Role::Secondary, Ink::Text3, "resume"),
        ui::icon_btn(
            look,
            icons::CLOSE,
            "Close",
            IconSize::Sm,
            false,
            Some(act(NewMsg::Close))
        ),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    let search = ui::field(look, "Filter projects", dialog.query.clone())
        .search()
        .id(Id::new(SEARCH_ID))
        .on_input(|query| act(NewMsg::Query(query)));
    column![top, search].spacing(SP3).into()
}

fn card<'a>(app: &App, look: &Look, dialog: &NewDialog, narrow: bool) -> Element<'a, Msg> {
    let listed = matches(app, &dialog.query);
    let project = listed.get(dialog.selected);
    let columns = row![
        container(projects(app, look, dialog, &listed))
            .width(Length::FillPortion(115))
            .padding(SP4),
        container(if dialog.race_form {
            race_form(app, look, dialog)
        } else {
            let old = agents(app, look, dialog, project);
            if project.is_some_and(|project| {
                dialog
                    .race_repo
                    .as_ref()
                    .is_some_and(|(id, found)| id == &project.id && *found)
            }) {
                column![
                    ui::scroll_fit(look, old, LIST_HEIGHT),
                    ui::btn(look, ui::Kind::Ghost, "Give one task to several agents")
                        .size(Size::Sm)
                        .on_press(act(NewMsg::RaceForm(true))),
                ]
                .spacing(SP2)
                .into()
            } else {
                old
            }
        })
        .height(Length::Fixed(LIST_HEIGHT))
        .width(Length::FillPortion(100))
        .padding(SP4),
    ];
    // The line stands over the columns, so it takes their height and adds none.
    let line = row![
        Space::new().width(Length::FillPortion(115)),
        ui::seam_v(look),
        Space::new().width(Length::FillPortion(100)),
    ];
    let columns = stack![columns, line];
    let setup = project.map(|_| act(NewMsg::SetupOpen));
    let worktree = row![
        container(ui::check(
            look,
            "Use its own worktree",
            dialog.worktree,
            |on| act(NewMsg::Worktree(on))
        ))
        .width(Length::Fill),
        ui::btn(look, ui::Kind::Ghost, "Worktree setup…")
            .size(Size::Sm)
            .on_press_maybe(setup),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    let mut below = column![worktree].spacing(SP2);
    if let Some(found) = suggestion(look, dialog, project) {
        below = below.push(found);
    }
    let agent = project.map(|project| (agent_of(dialog, project), project.name.clone()));
    let start_label = agent.as_ref().map_or("Start".to_string(), |(kind, name)| {
        format!("Start {} in {}", kind.label(), ui::fit_text(name, 28))
    });
    let mut actions = row![].spacing(SP2).align_y(Vertical::Center);
    if !narrow {
        actions = actions.push(ui::line(
            look,
            Role::Secondary,
            Ink::Text3,
            "Tab switches agent",
        ));
    }
    actions = actions.push(Space::new().width(Length::Fill));
    if !dialog.race_form {
        actions = actions
            .push(
                ui::btn(look, ui::Kind::Ghost, "Save as preset…")
                    .on_press_maybe(project.map(|_| act(NewMsg::SavePreset))),
            )
            .push(ui::btn(look, ui::Kind::Ghost, "Cancel").on_press(act(NewMsg::Close)))
            .push(
                ui::btn(look, ui::Kind::Primary, start_label).on_press_maybe(
                    project
                        .filter(|_| app.link.is_some())
                        .map(|_| act(NewMsg::Start(dialog.selected))),
                ),
            );
    } else {
        actions =
            actions.push(ui::btn(look, ui::Kind::Ghost, "Cancel").on_press(act(NewMsg::Close)));
    }
    let body = column![
        container(head(look, dialog)).padding(Padding {
            top: SP3,
            bottom: SP3,
            left: SP4,
            right: SP4,
        }),
        ui::seam(look),
        columns,
        container(below).padding(Padding {
            top: 0.0,
            bottom: SP3,
            left: SP4,
            right: SP4,
        }),
        ui::seam(look),
        container(actions).padding([SP3, SP4]),
    ];
    dialog_shell(look, body, WIDTH)
}

pub(super) fn layer(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let dialog = app.start.new.as_ref()?;
    let look = Look::new(p);
    let backdrop = mouse_area(
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(act(NewMsg::Close));
    let shown = iced::widget::responsive(move |size| {
        let narrow = size.width < 700.0;
        container(crate::ui::focus::layer(opaque(card(
            app, &look, dialog, narrow,
        ))))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: TOP_BAR,
            bottom: SP4,
            left: SP4,
            right: SP4,
        })
        .align_x(Horizontal::Center)
        .into()
    });
    Some(stack![backdrop, shown].into())
}
