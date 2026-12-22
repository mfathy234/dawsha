//! The Missions board: mission selection, progress, task tabs and confirmations.

use super::missions_details::{details, when};
use super::missions_wizard::{replace_dialog, wizard_form};
use crate::app::{AgentMsg, App, Msg};
use crate::missions_ui::board::{self, MilestoneGroup, NextStep, TaskKey};
use crate::missions_ui::gate::{Ask, MissionAction};
use crate::missions_ui::{MissionTab, MissionsState};
use crate::theme::Palette;
use crate::ui::{self, Ink, Look, Role, Tone};
use dawsha_missions::view::MissionView;
use dawsha_missions::Autonomy;
use iced::widget::{column, container, row, scrollable, Space};
use iced::{Element, Length};

/// The whole Missions layout, in place of the pane grid.
pub(super) fn missions_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let content = match &app.missions.wizard {
        Some(wizard) => wizard_form(
            wizard,
            &app.missions.goal,
            &app.settings.recent_folders,
            &app.missions.missions,
            p,
        ),
        None => board_page(&app.missions, app.settings.mission_agent_access, p),
    };
    if let Some(dialog) = replace_dialog(&app.missions, p) {
        return ui::modal(&look, Space::new(), dialog, Msg::CancelLoadSaved);
    }
    if let Some(ask) = &app.missions.ask {
        ui::modal(&look, content, ask_dialog(ask, p), Msg::CancelMissionAsk)
    } else {
        content
    }
}

fn access_row(on: bool, look: &Look) -> Element<'static, Msg> {
    ui::setting_row(
        look,
        "Agent access to Missions",
        Some("Regular Claude and Codex chats in the same project can see mission status and create unapproved drafts. They cannot approve, start, run or edit plans. After turning this on, open a new pane. Turning it off revokes access immediately.".into()),
        ui::toggle(look, on, |on| Msg::Agent(AgentMsg::MissionAccess(on))),
    )
}

fn board_page(state: &MissionsState, access: bool, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut page =
        column![access_row(access, &look), picker(state, &look)].spacing(ui::tokens::SP4);
    if let Some(notice) = &state.notice {
        page = page.push(ui::callout(
            &look,
            ui::Severity::Error,
            notice.clone(),
            None,
        ));
    }
    if let Some(error) = &state.error {
        page = page.push(error_note(error, &look));
    } else if !state.loaded {
        page = page.push(ui::loading(&look, "Loading missions…"));
    } else if let Some(m) = state.current() {
        page = page.push(
            row![board(m, state, &look), details(state, m, p)]
                .spacing(ui::tokens::SP4)
                .height(Length::Fill),
        );
    } else {
        page = page.push(ui::empty(
            &look,
            "No missions yet.",
            "Create a mission to plan and review work.",
            vec![],
        ));
    }
    ui::page_fixed(page)
}

fn error_note<'a>(error: &str, look: &Look) -> Element<'a, Msg> {
    column![
        ui::tc(look, Role::Body, Ink::Danger, error.to_string()),
        ui::btn(look, ui::Kind::Default, "Try again").on_press(Msg::MissionsRead),
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

fn picker<'a>(state: &MissionsState, look: &Look) -> Element<'a, Msg> {
    let mut items =
        column![ui::btn(look, ui::Kind::Primary, "New mission").on_press(Msg::NewMission)]
            .spacing(ui::tokens::SP2);
    let current = state.current().map(|m| m.id.as_str());
    for m in &state.missions {
        let done = m.tasks.iter().filter(|task| task.state == "done").count();
        let total = m.tasks.len();
        let pill = board::status_pill(m);
        let tone = match pill.key {
            "complete" => Tone::Done,
            "paused" => Tone::Needs,
            "running" => Tone::Accent,
            _ => Tone::Muted,
        };
        let progress = container(ui::bar(
            look,
            Some(fraction(done, total)),
            ui::BarSize::Sm,
            ui::Level::Normal,
            false,
        ))
        .width(Length::Fixed(64.0));
        items = items.push(
            ui::list_row(look, m.plan.title.clone())
                .secondary(format!("{done} of {total} tasks done"))
                .trailing(ui::chip::<Msg>(look, tone, pill.label))
                .trailing(progress)
                .selected(current == Some(m.id.as_str()))
                .on_press(Msg::SelectMission(m.id.clone())),
        );
    }
    items.into()
}

fn board(m: &MissionView, state: &MissionsState, look: &Look) -> Element<'static, Msg> {
    let mut content = column![header(m, look)].spacing(ui::tokens::SP4);
    if let Some(step) = board::next_step(m) {
        content = content.push(callout(&step, look));
    }
    content = content
        .push(tabs(state.tab, look))
        .push(tab_content(m, state.tab, state.task, look));
    scrollable(content)
        .spacing(ui::tokens::SP3)
        .height(Length::Fill)
        .width(Length::FillPortion(3))
        .into()
}

fn header(m: &MissionView, look: &Look) -> Element<'static, Msg> {
    let mut actions = row![].spacing(ui::tokens::SP2);
    if let Some(edit) = edit_button(m, look) {
        actions = actions.push(edit);
    }
    if let Some(action) = action_button(m, look) {
        actions = actions.push(action);
    }
    let heading = row![
        ui::t(look, Role::PageTitle, m.plan.title.clone()),
        Space::new().width(Length::Fill),
        actions
    ]
    .spacing(ui::tokens::SP3);
    column![heading, status_line(m, look), milestone_bars(m, look)]
        .spacing(ui::tokens::SP3)
        .into()
}

fn status_line(m: &MissionView, look: &Look) -> Element<'static, Msg> {
    let pill = board::status_pill(m);
    let tone = match pill.key {
        "complete" => Tone::Done,
        "paused" => Tone::Needs,
        "running" => Tone::Accent,
        _ => Tone::Muted,
    };
    let done = m.tasks.iter().filter(|t| t.state == "done").count();
    let active = m.tasks.iter().filter(|t| t.active).count();
    let mode = match m.plan.autonomy {
        Autonomy::Step => "pauses after each dispatch",
        Autonomy::Continuous => "continuous",
    };
    let workers = if m.status == "draft" {
        let n = usize::try_from(m.plan.parallel).unwrap_or(0);
        format!(
            "{n} {} at a time once started",
            plural(n, "worker", "workers")
        )
    } else {
        format!("{active} {} running", plural(active, "worker", "workers"))
    };
    let meta = format!(
        ", {done} of {} tasks done, {workers}, {mode}",
        m.tasks.len()
    );
    row![
        ui::chip::<Msg>(look, tone, pill.label),
        ui::t(look, Role::Secondary, meta)
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

fn edit_button(m: &MissionView, look: &Look) -> Option<Element<'static, Msg>> {
    if m.status == "running" || m.tasks.iter().any(|t| t.active) {
        return None;
    }
    Some(
        ui::btn(look, ui::Kind::Default, "Edit plan")
            .on_press(Msg::EditMissionPlan)
            .into(),
    )
}

fn action_button(m: &MissionView, look: &Look) -> Option<Element<'static, Msg>> {
    let (label, action) = match m.status.as_str() {
        "draft" => ("Approve and start", MissionAction::Start),
        "running" => ("Pause", MissionAction::Pause),
        "paused" => ("Resume", MissionAction::Resume),
        _ => return None,
    };
    Some(
        ui::btn(look, ui::Kind::Primary, label)
            .on_press(Msg::AskMission(action, 0))
            .into(),
    )
}

fn milestone_bars(m: &MissionView, look: &Look) -> Element<'static, Msg> {
    let mut bars = row![].spacing(ui::tokens::SP3).width(Length::Fill);
    for group in board::milestones(m) {
        bars = bars.push(milestone_bar(&group, look));
    }
    bars.into()
}

fn milestone_bar(group: &MilestoneGroup, look: &Look) -> Element<'static, Msg> {
    let total = group.indexes.len();
    let counted = group.done + group.review + group.work + group.failed;
    let value = fraction(counted, total);
    let label = board::milestone_label(&group.name).to_string();
    let estimate = format!(
        "{total} {}, about {}",
        plural(total, "task", "tasks"),
        board::duration(group.minutes)
    );
    ui::card(
        look,
        column![
            ui::bar(look, Some(value), ui::BarSize::Sm, ui::Level::Normal, false),
            ui::t(look, Role::CardTitle, label),
            ui::t(look, Role::Caption, estimate),
        ]
        .spacing(ui::tokens::SP2),
    )
    .width(Length::FillPortion(group_portion(total)))
    .into()
}

fn fraction(part: usize, total: usize) -> f32 {
    if total == 0 {
        return 0.0;
    }
    let mut numerator = 0.0_f32;
    let mut denominator = 0.0_f32;
    for _ in 0..part {
        numerator += 1.0;
    }
    for _ in 0..total {
        denominator += 1.0;
    }
    numerator / denominator
}

fn group_portion(count: usize) -> u16 {
    u16::try_from(count.max(1)).unwrap_or(u16::MAX)
}

fn callout<'a>(step: &NextStep, look: &Look) -> Element<'a, Msg> {
    let severity = if step.bad {
        ui::Severity::Error
    } else {
        ui::Severity::Info
    };
    ui::callout(
        look,
        severity,
        format!("{}  {}", step.title, step.text),
        None,
    )
}

fn tabs(current: MissionTab, look: &Look) -> Element<'static, Msg> {
    let items = MissionTab::ALL
        .into_iter()
        .map(|tab| ui::segment(tab.label(), current == tab, Msg::SetMissionTab(tab)))
        .collect();
    ui::segmented(look, ui::SegStyle::Quiet, false, items)
}

fn tab_content(
    m: &MissionView,
    tab: MissionTab,
    focused: usize,
    look: &Look,
) -> Element<'static, Msg> {
    match tab {
        MissionTab::Tasks => task_groups(m, false, focused, look),
        MissionTab::Review => task_groups(m, true, focused, look),
        MissionTab::Activity => activity(m, look),
        MissionTab::SharedState => shared_state(m, look),
    }
}

fn task_groups(
    m: &MissionView,
    review_only: bool,
    focused: usize,
    look: &Look,
) -> Element<'static, Msg> {
    if review_only && board::review_indexes(m).is_empty() {
        return ui::empty_line(look, "No tasks waiting for review.");
    }
    let mut list = column![].spacing(ui::tokens::SP2);
    for group in board::milestones(m) {
        let shown: Vec<usize> = group
            .indexes
            .iter()
            .copied()
            .filter(|&i| !review_only || m.tasks.get(i).is_some_and(|t| t.state == "review"))
            .collect();
        if shown.is_empty() {
            continue;
        }
        list = list.push(milestone_heading(&group, look));
        for i in shown {
            list = list.push(task_row(m, i, i == focused, look));
        }
    }
    list.into()
}

fn milestone_heading(group: &MilestoneGroup, look: &Look) -> Element<'static, Msg> {
    let total = group.indexes.len();
    let suffix = format!(
        "{total} {}, about {}",
        plural(total, "task", "tasks"),
        board::duration(group.minutes)
    );
    row![
        ui::t(
            look,
            Role::SectionTitle,
            board::milestone_label(&group.name).to_string()
        ),
        Space::new().width(Length::Fill),
        ui::t(look, Role::Secondary, suffix)
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

fn task_row(m: &MissionView, i: usize, focused: bool, look: &Look) -> Element<'static, Msg> {
    let Some(task) = m.plan.tasks.get(i) else {
        return Space::new().into();
    };
    let key = board::task_key(m, i).unwrap_or(TaskKey::Queued);
    let mut meta = vec![task.id.clone(), board::prerequisite_text(m, i)];
    if let Some(worker) = m.tasks.get(i).and_then(|t| t.worker.as_deref()) {
        meta.push(board::worker_label(m, worker));
    }
    meta.push(format!(
        "{} · {}% quota",
        board::duration(task.minutes),
        task.quota
    ));
    let tone = match key {
        TaskKey::Done => Tone::Done,
        TaskKey::Review | TaskKey::Interrupted => Tone::Needs,
        TaskKey::Work => Tone::Accent,
        TaskKey::Failed => Tone::Error,
        TaskKey::Queued => Tone::Muted,
    };
    ui::list_row(look, board::task_heading(&task.title).to_string())
        .secondary(meta.join(" · "))
        .trailing(ui::chip::<Msg>(look, tone, board::task_word(m, i)))
        .selected(focused)
        .on_press(Msg::SelectMissionTask(i))
        .into()
}

fn activity(m: &MissionView, look: &Look) -> Element<'static, Msg> {
    let mut list = column![].spacing(ui::tokens::SP2);
    for event in &m.events {
        list = list.push(ui::list_row(look, event.action.clone()).meta(when(event.at)));
    }
    list.into()
}

fn shared_state(m: &MissionView, look: &Look) -> Element<'static, Msg> {
    let mut content = column![
        ui::t(look, Role::SectionTitle, "Constraints"),
        ui::t(look, Role::Body, m.plan.constraints.clone()),
    ]
    .spacing(ui::tokens::SP2);
    if let Some(bases) = &m.plan.bases {
        for (repo, sha) in bases {
            let short: String = sha.chars().take(9).collect();
            content = content.push(
                row![
                    ui::t(look, Role::Body, repo.clone()),
                    ui::t(look, Role::MonoSm, short)
                ]
                .spacing(ui::tokens::SP3),
            );
        }
    }
    for (i, task) in m.tasks.iter().enumerate() {
        if task.checkpoint.is_none() && task.summary.is_none() {
            continue;
        }
        let id = m
            .plan
            .tasks
            .get(i)
            .map_or("", |t| t.id.as_str())
            .to_string();
        content = content.push(ui::card(
            look,
            column![
                ui::t(look, Role::CardTitle, id),
                ui::t(
                    look,
                    Role::MonoSm,
                    task.checkpoint.clone().unwrap_or_default()
                ),
                ui::t(
                    look,
                    Role::Secondary,
                    task.summary.clone().unwrap_or_default()
                ),
            ]
            .spacing(ui::tokens::SP1),
        ));
    }
    content.into()
}

fn ask_dialog(ask: &Ask, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let mut body = column![ui::t(&look, Role::Body, ask.body.clone())].spacing(ui::tokens::SP3);
    for (id, command) in &ask.commands {
        body = body.push(ui::tile(
            &look,
            ui::Tile::Well,
            ui::t(&look, Role::MonoSm, format!("{id}: {command}")),
        ));
    }
    let confirm_kind = if ask.danger {
        ui::Kind::Danger
    } else {
        ui::Kind::Primary
    };
    let actions = vec![
        ui::btn(&look, ui::Kind::Default, "Cancel")
            .on_press(Msg::CancelMissionAsk)
            .into(),
        ui::btn(&look, confirm_kind, ask.label.clone())
            .on_press(Msg::ConfirmMissionAsk)
            .into(),
    ];
    ui::dialog_frame(&look, ask.title.clone(), body.into(), actions)
}

fn plural<'a>(count: usize, one: &'a str, many: &'a str) -> &'a str {
    if count == 1 {
        one
    } else {
        many
    }
}
