//! The New mission dialog: goal, repository, agent and concurrent worker limit.

use crate::app::Msg;
use crate::missions_ui::WizardState;
use crate::recent;
use crate::theme::Palette;
use crate::ui::{self, Look, Role};
use dawsha_missions::AGENTS;
use iced::widget::{column, text_editor, Space};
use iced::Element;

/// The most workers an agent brings to a mission: its implementer and its reviewer.
const MOST_WORKERS: i64 = 2;

/// The New mission form in place of the board. The goal editor keeps its cursor and selection.
pub(super) fn wizard_form<'a>(
    wizard: &WizardState,
    goal: &'a text_editor::Content,
    recent: &[String],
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
        folder_list(recent, wizard.draft.folder.as_deref(), &look),
        agent_choices(&wizard.draft.agent, &look),
        cap_choices(wizard.draft.cap, &look),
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
    let save = ui::btn(&look, ui::Kind::Primary, "Save draft")
        .on_press_maybe((!wizard.saving).then_some(Msg::SaveNewMission));
    let actions = vec![
        ui::btn(&look, ui::Kind::Default, "Cancel")
            .on_press(Msg::CancelNewMission)
            .into(),
        save.into(),
    ];
    ui::modal(
        &look,
        Space::new(),
        ui::dialog_frame(&look, heading, body.into(), actions),
        Msg::CancelNewMission,
    )
}

fn save_hint(wizard: &WizardState) -> &'static str {
    if wizard.editing.is_some() {
        "Saving replaces the plan. Saved work can be reset, so you confirm first."
    } else {
        "Saving a draft starts no workers. Approve separately after reviewing the plan."
    }
}

fn folder_list(recent: &[String], chosen: Option<&str>, look: &Look) -> Element<'static, Msg> {
    let mut items = column![ui::t(look, Role::Label, "Repository")].spacing(ui::tokens::SP1);
    for folder in recent {
        let selected = chosen == Some(folder.as_str());
        items = items.push(
            ui::list_row(look, recent::label(folder))
                .selected(selected)
                .on_press(Msg::MissionFolder(folder.clone())),
        );
    }
    items.into()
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
