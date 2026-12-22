//! The New mission dialog: goal, repository, agent and concurrent worker limit.

use crate::app::Msg;
use crate::missions_ui::{MissionsState, WizardState};
use crate::recent;
use crate::theme::Palette;
use crate::ui::{self, Look, Role};
use dawsha_missions::view::MissionView;
use dawsha_missions::AGENTS;
use iced::widget::{column, text_editor, Space};
use iced::Element;

/// The most workers an agent brings to a mission: its implementer and its reviewer.
const MOST_WORKERS: i64 = 2;
/// The most characters of a mission's title on the Replace button; the question above names it in full.
const TITLE_ON_BUTTON: usize = 32;

/// The New mission form in place of the board. The goal editor keeps its cursor and selection.
pub(super) fn wizard_form<'a>(
    wizard: &WizardState,
    goal: &'a text_editor::Content,
    recent: &[String],
    missions: &[MissionView],
    p: Palette,
) -> Element<'a, Msg> {
    let look = Look::new(p);
    let heading = if wizard.editing.is_some() {
        "Replan this mission"
    } else {
        "What should this mission deliver?"
    };
    let mut body = column![
        ui::t(&look, Role::Secondary, "Describe the goal. Headings become milestones, list items become tasks, and acceptance criteria and scope sections are read with them."),
        ui::t(&look, Role::Label, "Goal"),
        ui::code_editor(&look, goal, Msg::MissionGoal, 160.0),
        saved_missions(missions, &look),
        folder_list(recent, &wizard.draft.repositories, &look),
        agent_choices(&wizard.draft.agent, &look),
        cap_choices(wizard.draft.cap, &look),
        preview(wizard, &look),
        ui::t(&look, Role::Secondary, save_hint(wizard)),
    ]
    .spacing(ui::tokens::SP3);
    if recent.is_empty() {
        body = body.push(ui::callout(
            &look,
            ui::Severity::Info,
            "Add a Git repository to Dawsha first.",
            None,
        ));
    }
    if let Some(error) = &wizard.error {
        body = body.push(ui::callout(&look, ui::Severity::Error, error.clone(), None));
    }
    let analyze = ui::btn(&look, ui::Kind::Default, "Analyze")
        .on_press_maybe((!wizard.saving && !wizard.analyzing).then_some(Msg::AnalyzeMission));
    let save = ui::btn(&look, ui::Kind::Primary, "Save draft").on_press_maybe(
        (!wizard.saving && !wizard.analyzing && wizard.analysis.is_some())
            .then_some(Msg::SaveNewMission),
    );
    let actions = vec![
        ui::btn(&look, ui::Kind::Default, "Cancel")
            .on_press(Msg::CancelNewMission)
            .into(),
        analyze.into(),
        save.into(),
    ];
    ui::modal(
        &look,
        Space::new(),
        ui::dialog_frame(&look, heading, body.into(), actions),
        Msg::CancelNewMission,
    )
}

/// Asks before a saved mission replaces the text the person typed, naming the mission.
pub(super) fn replace_dialog(state: &MissionsState, p: Palette) -> Option<Element<'static, Msg>> {
    let id = state.pending_load.as_ref()?;
    let title = &state.missions.iter().find(|m| &m.id == id)?.plan.title;
    let look = Look::new(p);
    let mut short: String = title.chars().take(TITLE_ON_BUTTON).collect();
    if short.len() < title.len() {
        short.push('…');
    }
    Some(ui::dialog_frame(
        &look,
        format!("Replace your goal with \"{title}\"?"),
        ui::t(
            &look,
            Role::Body,
            format!("The text you typed is replaced by the unfinished tasks of \"{title}\". The saved mission stays unchanged."),
        )
        .into(),
        vec![
            ui::btn(&look, ui::Kind::Ghost, "Keep my text")
                .on_press(Msg::CancelLoadSaved)
                .into(),
            ui::btn(&look, ui::Kind::Danger, format!("Replace with {short}"))
                .on_press(Msg::ConfirmLoadSaved)
                .into(),
        ],
    ))
}

fn saved_missions(missions: &[MissionView], look: &Look) -> Element<'static, Msg> {
    let mut items = column![
        ui::t(look, Role::Label, "Load saved missions"),
        ui::t(
            look,
            Role::Secondary,
            "Import unfinished tasks as a new plan. The saved mission stays unchanged."
        )
    ]
    .spacing(ui::tokens::SP1);
    let mut found = false;
    for mission in missions {
        let remaining = mission
            .plan
            .tasks
            .iter()
            .enumerate()
            .filter(|(index, _)| {
                mission
                    .tasks
                    .get(*index)
                    .is_none_or(|task| task.state != "done")
            })
            .count();
        if remaining == 0 {
            continue;
        }
        found = true;
        items = items.push(
            ui::list_row(look, mission.plan.title.clone())
                .secondary(format!("{remaining} unfinished tasks"))
                .on_press(Msg::LoadSavedMission(mission.id.clone())),
        );
    }
    if !found {
        items = items.push(ui::t(look, Role::Secondary, "No unfinished tasks found."));
    }
    ui::card(look, items).into()
}

fn save_hint(wizard: &WizardState) -> &'static str {
    if wizard.editing.is_some() {
        "Saving replaces the plan. Saved work can be reset, so you confirm first."
    } else {
        "Saving a draft starts no workers. Approve separately after reviewing the plan."
    }
}

fn folder_list(recent: &[String], chosen: &[String], look: &Look) -> Element<'static, Msg> {
    let mut items = column![
        ui::t(look, Role::Label, "Repositories (up to 10)"),
        ui::t(
            look,
            Role::Secondary,
            format!("{} of 10 selected", chosen.len())
        )
    ]
    .spacing(ui::tokens::SP1);
    for folder in recent {
        let selected = chosen.iter().any(|candidate| candidate == folder);
        items = items.push(
            ui::list_row(look, recent::label(folder))
                .selected(selected)
                .on_press(Msg::MissionFolder(folder.clone())),
        );
    }
    items.into()
}

fn preview<'a>(wizard: &WizardState, look: &Look) -> Element<'a, Msg> {
    if wizard.analyzing {
        return ui::loading(look, "Analyzing committed repository files");
    }
    let Some(analysis) = wizard.analysis.as_ref() else {
        return ui::callout(
            look,
            ui::Severity::Info,
            "Analyze the selected repositories to preview tasks before saving.",
            None,
        );
    };
    let mut lines: iced::widget::Column<'static, Msg> = column![
        ui::t(look, Role::SectionTitle, analysis.title.clone()),
        ui::t(
            look,
            Role::Secondary,
            format!(
                "{} tasks · {} planning questions",
                analysis.tasks.len(),
                analysis.questions.len()
            )
        )
    ]
    .spacing(ui::tokens::SP1);
    for task in analysis.tasks.iter().take(20) {
        lines = lines.push(ui::list_row(look, task.title.clone()).secondary(task.repo.clone()));
    }
    if analysis.tasks.len() > 20 {
        lines = lines.push(ui::t(
            look,
            Role::Secondary,
            format!("{} more tasks", analysis.tasks.len() - 20),
        ));
    }
    for question in analysis.questions.iter().take(30) {
        lines = lines.push(ui::callout(
            look,
            ui::Severity::Warning,
            question.clone(),
            None,
        ));
    }
    ui::card(look, lines).into()
}

fn agent_label(agent: &str) -> &'static str {
    match agent {
        "claude" => "Claude",
        "codex" => "Codex",
        _ => "Antigravity",
    }
}

fn agent_choices(chosen: &str, look: &Look) -> Element<'static, Msg> {
    let items = AGENTS
        .iter()
        .map(|agent| {
            ui::segment(
                agent_label(agent),
                chosen == *agent,
                Msg::MissionAgent(agent.to_string()),
            )
        })
        .collect();
    column![
        ui::t(look, Role::Label, "Agent"),
        ui::segmented(look, ui::SegStyle::Quiet, false, items)
    ]
    .spacing(ui::tokens::SP1)
    .into()
}

fn cap_choices(chosen: i64, look: &Look) -> Element<'static, Msg> {
    let items = [(1, "1"), (MOST_WORKERS, "2")]
        .into_iter()
        .map(|(n, label)| ui::segment(label, chosen == n, Msg::MissionCap(n)))
        .collect();
    column![
        ui::t(look, Role::Label, "Concurrent jobs"),
        ui::segmented(look, ui::SegStyle::Quiet, false, items)
    ]
    .spacing(ui::tokens::SP1)
    .into()
}
