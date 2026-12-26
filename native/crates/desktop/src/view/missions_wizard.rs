//! The New mission page: its head with the six steps, the foot with Cancel, Back and the next step, and the first two steps.
//! The later steps are in `missions_wizard_plan`.

use super::missions_wizard_plan as plan;
use crate::app::{App, Msg, WizardMsg, MISSION_BODY};
use crate::missions_ui::steps::repo_name;
use crate::missions_ui::wizard::{ImportMode, Summary, WizardState, STEPS};
use crate::services::usage_projects;
use crate::theme::Palette;
use crate::ui::{self, wizard as page, Ink, Look, Role};
use iced::alignment::Vertical;
use iced::widget::{column, container, responsive, row, Space};
use iced::{Element, Length};

/// The tallest the list of repositories gets before it scrolls.
const REPOSITORIES: f32 = 260.0;

/// The form in place of the board.
pub(super) fn wizard_page(app: &App, p: Palette) -> Element<'_, Msg> {
    responsive(move |size| match &app.missions.wizard {
        Some(state) => form(app, state, p, size.width),
        None => Space::new().into(),
    })
    .into()
}

fn form<'a>(app: &'a App, state: &'a WizardState, p: Palette, width: f32) -> Element<'a, Msg> {
    let look = Look::new(p);
    let steps = page::steps(&look, &STEPS, state.step, state.first_step(), |i| {
        Msg::Wizard(WizardMsg::Step(i))
    });
    let title = if state.editing.is_some() {
        "Edit mission"
    } else {
        "New mission"
    };
    let body = match state.step {
        0 => source(app, state, &look),
        1 => repositories(app, state, &look),
        2 => plan::analysis(app, state, &look),
        3 => plan::milestones(app, state, &look),
        4 => plan::workers(state, &look),
        _ => super::missions_wizard_review::review(app, state, &look),
    };
    page::page(
        &look,
        MISSION_BODY,
        width,
        page::head(&look, title, steps, width),
        body,
        foot(state, &look, width),
    )
}

fn foot<'a>(state: &WizardState, look: &Look, width: f32) -> Element<'a, Msg> {
    let free = !state.pending();
    let cancel = ui::btn(look, ui::Kind::Ghost, "Cancel")
        .size(ui::Size::Md)
        .on_press_maybe((!state.saving).then_some(Msg::CancelNewMission));
    let mut end: Vec<Element<'a, Msg>> = Vec::new();
    if state.step > state.first_step() {
        let back = Msg::Wizard(WizardMsg::Step(state.step - 1));
        end.push(
            ui::btn(look, ui::Kind::Default, "Back")
                .on_press_maybe((!state.saving && !state.importing).then_some(back))
                .into(),
        );
    }
    let (label, message) = match state.step {
        0 => ("Choose repositories", Msg::Wizard(WizardMsg::Next)),
        1 => ("Analyze", Msg::AnalyzeMission),
        2 => ("Edit milestones", Msg::Wizard(WizardMsg::Next)),
        3 => ("Configure workers", Msg::Wizard(WizardMsg::Next)),
        4 => ("Review plan", Msg::Wizard(WizardMsg::Next)),
        _ => ("Save draft", Msg::SaveNewMission),
    };
    end.push(
        ui::btn(look, ui::Kind::Primary, label)
            .on_press_maybe(free.then_some(message))
            .into(),
    );
    page::foot(look, width, note(state, look), cancel.into(), end)
}

fn note<'a>(state: &WizardState, look: &Look) -> Option<Element<'a, Msg>> {
    if let Some(error) = &state.error {
        return Some(ui::tc(look, Role::Body, Ink::Danger, error.clone()).into());
    }
    let busy = if state.analyzing {
        "Analyzing committed repository files…"
    } else if state.importing {
        "Reading…"
    } else if state.saving {
        "Saving the draft…"
    } else {
        return None;
    };
    Some(ui::loading(look, busy))
}

fn source<'a>(app: &'a App, state: &'a WizardState, look: &Look) -> Vec<Element<'a, Msg>> {
    let modes = ImportMode::ALL
        .iter()
        .map(|(_, value, label)| ui::Choice::new(*value, *label))
        .collect();
    let mut body = vec![
        page::heading(look, "What should this mission deliver?"),
        page::hint(look, "Paste a goal or import a plan. Headings become milestones, list items become tasks, and acceptance criteria and scope sections are read with them."),
        page::labelled(
            look,
            "Import from",
            page::dropdown(look, modes, state.mode.value(), |v| {
                Msg::Wizard(WizardMsg::Mode(v))
            }),
        ),
    ];
    match state.mode {
        ImportMode::Document => body.push(document_row(state, look)),
        ImportMode::Issue => body.push(issue_row(app, state, look)),
        ImportMode::Prior => body.push(prior(app, state, look)),
    }
    if let Some(summary) = &state.summary {
        body.push(summary_box(summary, look));
    }
    body.push(page::labelled(
        look,
        "Goal or plan",
        page::area(look, &app.missions.editors.source, Msg::MissionGoal, 12),
    ));
    body.push(page::hint(look, "Planning runs locally. After approval, workers receive task details, constraints and committed contents of owned files. Remove credentials and private information."));
    body
}

fn document_row<'a>(state: &WizardState, look: &Look) -> Element<'a, Msg> {
    row![
        ui::btn(look, ui::Kind::Default, "Choose document")
            .on_press_maybe((!state.pending()).then_some(Msg::Wizard(WizardMsg::ChooseDocument))),
        Space::new().width(Length::Fill),
        ui::tc(
            look,
            Role::Caption,
            Ink::Text2,
            "Markdown or text, under 10 MB"
        ),
    ]
    .spacing(10)
    .align_y(Vertical::Center)
    .into()
}

fn issue_row<'a>(app: &'a App, state: &'a WizardState, look: &Look) -> Element<'a, Msg> {
    let projects = usage_projects(&app.settings.project_folders())
        .into_iter()
        .map(|project| {
            let name = crate::cli::project_name(app, &project.id);
            ui::Choice::new(project.id, name)
        })
        .collect();
    row![
        page::labelled(
            look,
            "Project",
            page::dropdown(look, projects, &state.issue_project, |v| {
                Msg::Wizard(WizardMsg::IssueProject(v))
            }),
        ),
        page::labelled(
            look,
            "Issue number",
            ui::field(look, "", &state.issue_number)
                .on_input(|v| Msg::Wizard(WizardMsg::IssueNumber(v)))
        ),
        ui::btn(look, ui::Kind::Default, "Import issue")
            .on_press_maybe((!state.pending()).then_some(Msg::Wizard(WizardMsg::ImportIssue))),
    ]
    .spacing(10)
    .align_y(Vertical::Bottom)
    .into()
}

fn prior<'a>(app: &'a App, state: &WizardState, look: &Look) -> Element<'a, Msg> {
    if !state.prior_shown {
        return row![ui::btn(look, ui::Kind::Default, "Load saved missions")
            .on_press(Msg::Wizard(WizardMsg::ShowPrior))]
        .into();
    }
    let mut list = column![page::hint(
        look,
        "Import unfinished tasks as a new plan. Previous branch history stays with the original mission."
    )]
    .spacing(ui::tokens::SP2);
    let mut found = false;
    for mission in &app.missions.missions {
        let remaining = crate::missions_ui::steps::unfinished_markdown(mission).0;
        if remaining == 0 {
            continue;
        }
        found = true;
        list = list.push(row![ui::btn(
            look,
            ui::Kind::Default,
            format!("{} ({remaining})", mission.plan.title)
        )
        .on_press(Msg::LoadSavedMission(mission.id.clone()))]);
    }
    if !found {
        list = list.push(page::hint(look, "No unfinished tasks found."));
    }
    list.into()
}

fn summary_box<'a>(summary: &Summary, look: &Look) -> Element<'a, Msg> {
    match summary {
        Summary::Problem(problem) => page::note_box(look, page::hint(look, problem.clone())),
        Summary::Tasks {
            heading,
            items,
            more,
        } => {
            let mut list = column![ui::t(look, Role::CardTitle, heading.clone())].spacing(2);
            for item in items {
                list = list.push(page::hint(look, format!("\u{200E}  •  {item}")));
            }
            if *more > 0 {
                list = list.push(page::hint(look, format!("  •  and {more} more")));
            }
            page::note_box(look, list.spacing(ui::tokens::SP1))
        }
    }
}

fn repositories<'a>(app: &'a App, state: &'a WizardState, look: &Look) -> Vec<Element<'a, Msg>> {
    let filter = state.filter.to_lowercase();
    let recent = app.settings.project_folders();
    let mut rows: Vec<Element<'a, Msg>> = recent
        .iter()
        .filter(|folder| {
            format!("{} {folder}", crate::cli::project_name(app, folder))
                .to_lowercase()
                .contains(&filter)
        })
        .map(|folder| {
            page::choice_row(
                look,
                crate::cli::project_name(app, folder),
                Some(folder.clone()),
                state.selected.contains(folder),
                Msg::MissionFolder(folder.clone()),
                true,
            )
        })
        .collect();
    if rows.is_empty() && !recent.is_empty() {
        rows.push(
            container(page::hint(look, "No repository matches that search."))
                .padding(ui::tokens::SP3)
                .into(),
        );
    }
    let mut body = vec![
        page::heading(look, "Choose up to ten repositories"),
        page::hint(
            look,
            "Analysis reads committed filenames at the current HEAD. Uncommitted changes stay in your checkout.",
        ),
        page::labelled(
            look,
            "Search repositories",
            ui::field(look, "", &state.filter).on_input(|v| Msg::Wizard(WizardMsg::Filter(v))),
        ),
        ui::t(
            look,
            Role::Caption,
            format!("{} of 10 selected", state.selected.len()),
        )
        .into(),
    ];
    if recent.is_empty() {
        body.push(page::hint(look, "Add a Git repository to Dawsha first."));
    } else {
        body.push(page::list_box(look, rows, REPOSITORIES));
    }
    body.push(page::labelled(
        look,
        "Constraints",
        page::area(
            look,
            &app.missions.editors.constraints,
            |a| Msg::Wizard(WizardMsg::Constraints(a)),
            3,
        ),
    ));
    body
}

/// The name a task's repository is shown by.
pub(super) fn repository_label(state: &WizardState, root: &str) -> String {
    repo_name(state, root)
}
