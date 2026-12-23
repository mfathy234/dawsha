//! The Missions layout: the agent access bar, then the New mission page or the board with the missions, the one shown and its
//! tasks. The panel of the chosen task is in `missions_details`.

use super::missions_details::details;
use super::missions_tabs::{activity, ask_dialog, shared_state};
use super::missions_wizard::wizard_page;
use crate::app::{AgentMsg, App, Msg, MISSION_DETAILS};
use crate::missions_ui::board::{self, MilestoneGroup, TaskKey};
use crate::missions_ui::gate::MissionAction;
use crate::missions_ui::{MissionTab, MissionsState};
use crate::settings::Theme;
use crate::theme::Palette;
use crate::ui::{self, mission as parts, Look, Role};
use dawsha_missions::view::MissionView;
use dawsha_missions::Autonomy;
use iced::widget::{column, container, responsive, row, Space};
use iced::{Element, Length, Padding};

/// Under this width the two columns of the board share it more evenly.
const NARROW: f32 = 850.0;
/// The space round and between the two columns.
const GAP: f32 = 14.0;
/// The widest a mission's name gets in the row above the board.
const NAME_MAX: f32 = 220.0;
/// The room a round button takes round its words.
const ROUND_SIDES: f32 = 30.0;
/// The space between the round buttons.
const ROUND_GAP: f32 = 10.0;

const ACCESS_HELP: &str = "Regular Claude and Codex chats in the same project can see mission status and create unapproved drafts. They cannot approve, start, run or edit plans. After turning this on, open a new pane. Turning it off revokes access immediately.";

/// The whole Missions layout, in place of the pane grid.
pub(super) fn missions_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let content = match &app.missions.wizard {
        Some(_) => wizard_page(app, p),
        None => board_page(&app.missions, app.settings.theme, p),
    };
    let access = ui::wizard::access_bar(
        &look,
        "Agent access to Missions",
        ACCESS_HELP,
        app.settings.mission_agent_access,
        |on| Msg::Agent(AgentMsg::MissionAccess(on)),
    );
    column![access, content].into()
}

/// The question a mission action waits for, over the whole window.
pub(super) fn ask_layer(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let ask = app.missions.ask.as_ref()?;
    Some(ui::dialog_layer(&Look::new(p), ask_dialog(ask, p)))
}

fn board_page(state: &MissionsState, theme: Theme, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    if let Some(error) = &state.error {
        return ui::page_fixed(ui::empty_page(
            &look,
            ui::icons::CIRCLE_ALERT,
            "Missions could not be read",
            error.clone(),
            vec![ui::btn(&look, ui::Kind::Default, "Try again")
                .on_press(Msg::MissionsRead)
                .into()],
        ));
    }
    if !state.loaded {
        return ui::page_fixed(ui::loading(&look, "Loading missions…"));
    }
    let Some(m) = state.current() else {
        return ui::page_fixed(ui::empty_page(
            &look,
            ui::icons::NAV_MISSIONS,
            "No missions yet",
            "A mission is a plan that several agents carry out and check, task by task.",
            vec![ui::btn(&look, ui::Kind::Primary, "New mission")
                .on_press(Msg::NewMission)
                .into()],
        ));
    };
    responsive(move |size| columns(state, m, theme, p, size.width)).into()
}

fn columns<'a>(
    state: &'a MissionsState,
    m: &'a MissionView,
    theme: Theme,
    p: Palette,
    width: f32,
) -> Element<'a, Msg> {
    let look = Look::new(p);
    let inner = width - 3.0 * GAP;
    let side = if width >= NARROW {
        (inner / 2.5).max(300.0)
    } else {
        (inner / 2.3).max(250.0)
    };
    let compact = width < NARROW;
    row![
        center(state, m, &look, compact),
        container(parts::panel(
            &look,
            MISSION_DETAILS,
            details(state, m, theme, &look, compact)
        ))
        .width(Length::Fixed(side))
    ]
    .spacing(GAP)
    .padding(GAP)
    .height(Length::Fill)
    .into()
}

fn center<'a>(
    state: &'a MissionsState,
    m: &'a MissionView,
    look: &Look,
    compact: bool,
) -> Element<'a, Msg> {
    let mut content = column![].width(Length::Fill);
    if let Some(notice) = &state.notice {
        content = content
            .push(ui::callout(look, ui::Severity::Error, notice.clone(), None))
            .push(Space::new().height(GAP));
    }
    content = content
        .push(picker(state, look))
        .push(Space::new().height(ui::tokens::SP5))
        .push(header(m, look, compact));
    if let Some(step) = board::next_step(m) {
        content = content
            .push(Space::new().height(18.0))
            .push(parts::next(look, step.title, step.text, step.bad));
    }
    content = content
        .push(Space::new().height(ui::tokens::SP5))
        .push(tabs(state.tab, look))
        .push(Space::new().height(ui::tokens::SP2))
        .push(ui::seam(look))
        .push(tab_content(m, state.tab, state.task, look));
    ui::scroll(
        look,
        container(content).padding(Padding {
            top: 4.0,
            right: ui::tokens::SP2,
            bottom: 28.0,
            left: 4.0,
        }),
    )
}

fn picker<'a>(state: &'a MissionsState, look: &Look) -> Element<'a, Msg> {
    let look = *look;
    responsive(move |size| pills(state, &look, size.width))
        .height(Length::Shrink)
        .into()
}

fn pills<'a>(state: &MissionsState, look: &Look, width: f32) -> Element<'a, Msg> {
    let current = state.current().map(|m| m.id.as_str());
    let pill_width = |words: &str| ui::text_width(words, Role::Body, None) + ROUND_SIDES;
    let names: Vec<(&str, String)> = state
        .missions
        .iter()
        .map(|m| {
            let full = m.plan.title.lines().next().unwrap_or_default();
            let room = NAME_MAX.min(width - ROUND_SIDES);
            (full, ui::fit_width(full, room, Role::Body, None))
        })
        .collect();
    let widths: Vec<f32> = names.iter().map(|(_, shown)| pill_width(shown)).collect();
    let chosen = state
        .missions
        .iter()
        .position(|m| current == Some(m.id.as_str()));
    let lead = pill_width("New mission");
    let more = pill_width("+99");
    let two_lines = listed(lead, &widths, chosen, more, width);
    let overflows = two_lines.len() < widths.len();
    let shown = if state.all_listed {
        (0..widths.len()).collect()
    } else {
        two_lines.clone()
    };
    let mut items = vec![parts::round(
        look,
        parts::Press::Choice(false),
        "New mission",
        Msg::NewMission,
        false,
    )];
    for i in shown {
        let (Some(m), Some((full, name))) = (state.missions.get(i), names.get(i)) else {
            continue;
        };
        let pill = parts::round(
            look,
            parts::Press::Choice(chosen == Some(i)),
            parts::ltr(&format!("{name}\u{200F}")),
            Msg::SelectMission(m.id.clone()),
            false,
        );
        items.push(if name == full {
            pill
        } else {
            ui::tip_on(look, pill, m.plan.title.clone())
        });
    }
    if overflows {
        let (words, all) = if state.all_listed {
            ("Show less".to_string(), false)
        } else {
            (format!("+{}", widths.len() - two_lines.len()), true)
        };
        items.push(parts::round(
            look,
            parts::Press::Choice(false),
            words,
            Msg::ListAllMissions(all),
            false,
        ));
    }
    parts::wrapped(items)
}

/// The missions that fit on two lines after "New mission", in their order. The chosen one is always among them.
fn listed(lead: f32, widths: &[f32], chosen: Option<usize>, more: f32, width: f32) -> Vec<usize> {
    let lines = |shown: &[usize], tail: Option<f32>| {
        let (mut lines, mut used) = (1, lead);
        let pills = shown.iter().filter_map(|&i| widths.get(i).copied());
        for pill in pills.chain(tail) {
            if used + ROUND_GAP + pill > width {
                lines += 1;
                used = pill;
            } else {
                used += ROUND_GAP + pill;
            }
        }
        lines
    };
    let all: Vec<usize> = (0..widths.len()).collect();
    if lines(&all, None) <= 2 {
        return all;
    }
    for count in (1..widths.len()).rev() {
        let mut shown: Vec<usize> = (0..count).collect();
        if let Some(chosen) = chosen.filter(|&i| i >= count) {
            shown.pop();
            shown.push(chosen);
        }
        if lines(&shown, Some(more)) <= 2 {
            return shown;
        }
    }
    chosen.into_iter().collect()
}

/// The primary action of a mission: retry what failed, else approve, pause or resume.
fn primary<'a>(m: &MissionView, look: &Look) -> Option<Element<'a, Msg>> {
    if m.status == "aborted" {
        return None;
    }
    let failed = m.tasks.iter().position(|t| t.state == "failed");
    let (label, action, index) = match failed {
        Some(i) => (
            format!("Retry {}", m.plan.tasks.get(i)?.id),
            MissionAction::Retry,
            i,
        ),
        None => match m.status.as_str() {
            "draft" => ("Approve and start".into(), MissionAction::Start, 0),
            "running" => ("Pause".into(), MissionAction::Pause, 0),
            "paused" => ("Resume".into(), MissionAction::Resume, 0),
            _ => return None,
        },
    };
    Some(
        ui::btn(look, ui::Kind::Primary, label)
            .on_press(Msg::AskMission(action, index))
            .into(),
    )
}

fn header<'a>(m: &MissionView, look: &Look, compact: bool) -> Element<'a, Msg> {
    let mut actions = Vec::new();
    if !matches!(m.status.as_str(), "running" | "aborted") && !m.tasks.iter().any(|t| t.active) {
        actions.push(parts::round(
            look,
            parts::Press::OnDark,
            "Edit plan",
            Msg::EditMissionPlan,
            false,
        ));
    }
    actions.extend(primary(m, look));
    if matches!(m.status.as_str(), "running" | "paused") {
        actions.push(parts::round(
            look,
            parts::Press::OnDark,
            "Abort mission",
            Msg::AskMission(MissionAction::Abort, 0),
            false,
        ));
    }
    let bars = board::milestones(m)
        .iter()
        .map(|group| bar(group, look))
        .collect();
    parts::head(
        look,
        &m.plan.title,
        actions,
        status_line(m, look),
        bars,
        compact,
    )
}

fn status_line<'a>(m: &MissionView, look: &Look) -> Element<'a, Msg> {
    let pill = board::status_pill(m);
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
    } else if m.status == "aborted" {
        "no more work starts".to_owned()
    } else {
        format!("{active} {} running", plural(active, "worker", "workers"))
    };
    row![
        parts::state(look, pill.label, pill.key, true),
        parts::head_words(look, format!("{done} of {} tasks done ·", m.tasks.len())),
        parts::head_words(look, format!("{workers} ·")),
        parts::head_words(look, mode)
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center)
    .wrap()
    .vertical_spacing(ui::tokens::SP1)
    .into()
}

fn bar<'a>(group: &MilestoneGroup, look: &Look) -> Element<'a, Msg> {
    let part = |units, color, striped| ui::bar::Part {
        units,
        color,
        striped,
    };
    parts::milestone_bar(
        look,
        board::milestone_label(&group.name),
        vec![
            part(group.done, look.p.accent, true),
            part(group.review, look.p.needs, false),
            part(group.work, look.p.working, false),
            part(group.failed, look.p.err, false),
        ],
        group.indexes.len(),
    )
}

fn tabs<'a>(current: MissionTab, look: &Look) -> Element<'a, Msg> {
    let items = MissionTab::ALL
        .into_iter()
        .map(|tab| ui::tab(tab.label(), current == tab, Msg::SetMissionTab(tab)))
        .collect();
    ui::tabs(look, true, items)
}

fn tab_content<'a>(
    m: &MissionView,
    tab: MissionTab,
    focused: usize,
    look: &Look,
) -> Element<'a, Msg> {
    match tab {
        MissionTab::Tasks => task_groups(m, false, focused, look),
        MissionTab::Review => task_groups(m, true, focused, look),
        MissionTab::Activity => activity(m, look),
        MissionTab::SharedState => shared_state(m, look),
    }
}

fn note<'a>(look: &Look, words: impl Into<String>) -> Element<'a, Msg> {
    container(ui::wizard::hint(look, words))
        .padding(Padding::from([ui::tokens::SP3, 0.0]))
        .into()
}

fn task_groups<'a>(
    m: &MissionView,
    review_only: bool,
    focused: usize,
    look: &Look,
) -> Element<'a, Msg> {
    if review_only && board::review_indexes(m).is_empty() {
        return note(look, "No tasks waiting for review.");
    }
    let mut list = column![].spacing(2);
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
        let total = group.indexes.len();
        let meta = format!(
            "{total} {}, about {}",
            plural(total, "task", "tasks"),
            board::duration(group.minutes)
        );
        list = list.push(parts::group(look, &group.name, meta));
        for i in shown {
            list = list.push(task_row(m, i, i == focused, look));
        }
    }
    list.into()
}

/// The key a task's state is coloured by.
pub(super) fn task_state(m: &MissionView, i: usize) -> &'static str {
    match board::task_key(m, i).unwrap_or(TaskKey::Queued) {
        TaskKey::Done => "done",
        TaskKey::Review => "review",
        TaskKey::Interrupted => "interrupted",
        TaskKey::Work => "work",
        TaskKey::Failed => "failed",
        TaskKey::Queued => "queued",
    }
}

fn task_row<'a>(m: &MissionView, i: usize, focused: bool, look: &Look) -> Element<'a, Msg> {
    let Some(task) = m.plan.tasks.get(i) else {
        return Space::new().into();
    };
    let mut meta = vec![task.id.clone(), board::prerequisite_text(m, i)];
    if let Some(worker) = m.tasks.get(i).and_then(|t| t.worker.as_deref()) {
        meta.push(board::worker_label(m, worker));
    }
    meta.push(format!(
        "{}, {}% quota",
        board::duration(task.minutes),
        task.quota
    ));
    parts::task(
        look,
        board::task_heading(&task.title),
        parts::state(look, board::task_word(m, i), task_state(m, i), false),
        meta,
        focused,
        Msg::SelectMissionTask(i),
    )
}

fn plural<'a>(count: usize, one: &'a str, many: &'a str) -> &'a str {
    if count == 1 {
        one
    } else {
        many
    }
}
