//! The "Ask two agents" dialog, the bar around a compared pair and its confirmations.

use super::{COMPARE_FOOT as FOOT, COMPARE_HEAD as HEAD};
use crate::app::compare::{slot_label, CompareAsk, CompareDialog, CompareMsg, Pair};
use crate::app::{App, Msg};
use crate::layout::Rect;
use crate::pane::Kind;
use crate::theme::Palette;
use crate::ui::{self, icons, Ink, Look, Role};
use dawsha_workspace::compare_sides;
use iced::alignment::Alignment;
use iced::widget::{column, container, row, Space};
use iced::{Background, Border, Element, Length, Padding};

const WIDTH: f32 = 560.0;
const PROMPT_HEIGHT: f32 = 92.0;

fn act(message: CompareMsg) -> Msg {
    Msg::Compare(message)
}

const AGENTS: [(Kind, &str); 3] = [
    (Kind::Claude, "claude"),
    (Kind::Codex, "codex"),
    (Kind::Antigravity, "agy"),
];

fn agent_select<'a>(look: &Look, dialog: &CompareDialog, slot: usize) -> Element<'a, Msg> {
    let choices = AGENTS
        .iter()
        .map(|(kind, key)| ui::picker::Choice::new(*key, kind.label()))
        .collect();
    let chosen = dialog.agents[slot].agent().unwrap_or("claude");
    let width = (WIDTH - 2.0 * ui::tokens::SP6 - ui::tokens::SP3) / 2.0;
    column![
        ui::t(look, Role::Label, format!("Agent {}", slot_label(slot))),
        ui::picker::select_field(look, choices, chosen, width, move |key| {
            let kind = AGENTS
                .iter()
                .find(|(_, known)| *known == key)
                .map_or(Kind::Claude, |(kind, _)| *kind);
            act(CompareMsg::Agent(slot, kind))
        }),
    ]
    .spacing(ui::tokens::SP1)
    .into()
}

fn note(dialog: &CompareDialog, folder: Option<&str>) -> String {
    let (Some(probe), Some(folder)) = (&dialog.probe, folder) else {
        return "Checking the folder...".to_string();
    };
    if !probe.is_repo {
        return "This folder is not a git repository, so both agents work in the same folder."
            .to_string();
    }
    if !probe.has_commits {
        return "This repository has no commits yet, so worktrees cannot start from HEAD."
            .to_string();
    }
    let [a, b] = compare_sides(folder, &dialog.short);
    let from = probe
        .branch
        .as_ref()
        .map_or(String::new(), |branch| format!(" from {branch}"));
    format!("Creates {} and {} on new branches{from}.", a.path, b.path)
}

fn dialog_view<'a>(app: &App, look: &Look, dialog: &'a CompareDialog) -> Element<'a, Msg> {
    let projects = crate::app::sidebar::projects(app);
    let folder = projects
        .iter()
        .find(|p| p.id == dialog.project)
        .map(|p| p.folder.clone());
    let choices = projects
        .iter()
        .map(|p| ui::picker::Choice::new(p.id.clone(), p.name.clone()))
        .collect();
    let usable = dialog
        .probe
        .as_ref()
        .is_some_and(|probe| probe.is_repo && probe.has_commits);
    let toggle = (usable && !dialog.busy)
        .then(|| Box::new(|on| act(CompareMsg::Worktrees(on))) as Box<dyn Fn(bool) -> Msg>);
    let mut body = column![
        ui::t(look, Role::DialogTitle, "Ask two agents"),
        ui::t(
            look,
            Role::Secondary,
            "Send one prompt to two agents at once and compare what they do."
        ),
        column![
            ui::t(look, Role::Label, "Project"),
            ui::picker::select_field(
                look,
                choices,
                &dialog.project,
                WIDTH - 2.0 * ui::tokens::SP6,
                |id| act(CompareMsg::Project(id))
            ),
        ]
        .spacing(ui::tokens::SP1),
        row![agent_select(look, dialog, 0), agent_select(look, dialog, 1)].spacing(ui::tokens::SP3),
        column![
            ui::t(look, Role::Label, "Prompt"),
            ui::text_box(
                look,
                &dialog.prompt,
                |action| act(CompareMsg::Prompt(action)),
                PROMPT_HEIGHT
            ),
        ]
        .spacing(ui::tokens::SP1),
        ui::check_maybe(
            look,
            "Start each in its own git worktree so their edits don't collide",
            dialog.worktrees,
            toggle
        ),
        ui::t(look, Role::Secondary, note(dialog, folder.as_deref())),
    ]
    .spacing(ui::tokens::SP3);
    if let Some(error) = &dialog.error {
        body = body.push(ui::callout(look, ui::Severity::Error, error.clone(), None));
    }
    let cancel = ui::btn(look, ui::Kind::Ghost, "Cancel")
        .on_press_maybe((!dialog.busy).then(|| act(CompareMsg::Cancel)));
    let label = if dialog.busy {
        "Starting..."
    } else {
        "Ask both"
    };
    let start = ui::btn(look, ui::Kind::Primary, label)
        .on_press_maybe((!dialog.busy && dialog.probe.is_some()).then(|| act(CompareMsg::Start)));
    let actions = row![Space::new().width(Length::Fill), cancel, start].spacing(ui::tokens::SP2);
    ui::dialog_card(look, WIDTH, body.push(actions))
}

fn ask_view<'a>(look: &Look, ask: &CompareAsk) -> Element<'a, Msg> {
    let (title, body, cancel, confirm, message) = match ask {
        CompareAsk::Close { title, body, .. } => (
            format!("{title}?"),
            body.clone(),
            "Cancel",
            title.clone(),
            CompareMsg::CloseConfirm,
        ),
        CompareAsk::Remove {
            side, slot, status, ..
        } => {
            let slot = slot_label(*slot);
            let plural = |count: usize| if count == 1 { "" } else { "s" };
            let (title, body, confirm) = if status.dirty_files > 0 || status.commits > 0 {
                (
                    format!("{slot} has work that is not saved elsewhere"),
                    format!(
                        "{} has {} uncommitted file{} and {} has {} commit{} of its own. Deleting them loses that work. They are kept unless you confirm.",
                        side.path,
                        status.dirty_files,
                        plural(status.dirty_files),
                        side.branch,
                        status.commits,
                        plural(status.commits)
                    ),
                    format!("Delete {}", side.branch),
                )
            } else {
                (
                    format!("Remove the worktree of {slot}?"),
                    format!("{} has no uncommitted files and {} has no commits of its own. Removing deletes that folder and the branch.", side.path, side.branch),
                    format!("Remove {}", side.branch),
                )
            };
            (
                title,
                body,
                "Keep worktree and branch",
                confirm,
                CompareMsg::RemoveConfirm,
            )
        }
    };
    ui::dialog_frame(
        look,
        title,
        ui::tc(look, Role::Body, Ink::Text2, body).into(),
        vec![
            ui::btn(look, ui::Kind::Default, cancel)
                .on_press(act(CompareMsg::CancelAsk))
                .into(),
            ui::btn(look, ui::Kind::Danger, confirm)
                .on_press(act(message))
                .into(),
        ],
    )
}

pub(super) fn layer(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let look = Look::new(p);
    let shown = match (&app.compare.ask, &app.compare.dialog) {
        (Some(ask), _) => ask_view(&look, ask),
        (None, Some(dialog)) => dialog_view(app, &look, dialog),
        (None, None) => return None,
    };
    Some(ui::dialog_layer(&look, shown))
}

fn strip<'a>(
    look: &Look,
    content: iced::widget::Row<'a, Msg>,
    width: f32,
    height: f32,
    top: bool,
) -> Element<'a, Msg> {
    let fill = look.p.chrome;
    let round = ui::tokens::R_CARD;
    let radius = if top {
        iced::border::top(round)
    } else {
        iced::border::bottom(round)
    };
    container(content.align_y(Alignment::Center).spacing(ui::tokens::SP3))
        .width(Length::Fixed(width))
        .center_y(Length::Fixed(height))
        .padding([0.0, ui::tokens::SP4])
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius,
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

fn quiet<'a>(look: &Look, label: &'static str, message: Option<CompareMsg>) -> Element<'a, Msg> {
    ui::btn(look, ui::Kind::Ghost, label)
        .size(ui::Size::Sm)
        .on_press_maybe(message.map(act))
        .into()
}

/// The group drawn behind a pair's panes: its ground, its header and its footer.
pub(super) fn group<'a>(app: &App, pair: &Pair, area: Rect, p: Palette) -> Element<'a, Msg> {
    let look = Look::new(p);
    let prompt = pair.prompt.split_whitespace().collect::<Vec<_>>().join(" ");
    let room = (area.w * 0.6 / 7.0).max(12.0) as usize;
    let head = row![
        ui::icon_ink(&look, icons::COMPARE, ui::tokens::ICON_MD, Ink::Accent),
        ui::line(&look, Role::Label, Ink::Text, "Compare"),
        container(ui::line(
            &look,
            Role::Body,
            Ink::Text3,
            ui::fit_text(&prompt, room.min(90))
        ))
        .width(Length::Fill),
        ui::line(&look, Role::MonoSm, Ink::Text3, pair.project.clone()),
    ];
    let short = pair.short.clone();
    let both = pair.sessions.iter().all(|session| {
        session.is_some_and(|id| app.panes.iter().any(|pane| pane.snapshot.session == id))
    });
    let mut foot = row![
        quiet(
            &look,
            "Keep A",
            both.then(|| CompareMsg::Keep(short.clone(), 0))
        ),
        quiet(
            &look,
            "Keep B",
            both.then(|| CompareMsg::Keep(short.clone(), 1))
        ),
        quiet(
            &look,
            "Keep both",
            Some(CompareMsg::KeepBoth(short.clone()))
        ),
        quiet(
            &look,
            "Diff A vs B",
            pair.sides.is_some().then_some(CompareMsg::Diff(short))
        ),
    ];
    if area.w >= 760.0 {
        // Beside the buttons: the companion usually sits in the far corner.
        foot = foot.push(Space::new().width(ui::tokens::SP3));
        foot = foot.push(ui::line(
            &look,
            Role::Secondary,
            Ink::Text3,
            "Keeping one closes the other, then offers to remove its worktree",
        ));
    }
    let surface = look.p.surface;
    container(column![
        strip(&look, head, area.w, HEAD - 1.0, true),
        ui::seam(&look),
        Space::new().height(Length::Fill),
        ui::seam(&look),
        strip(&look, foot, area.w, FOOT - 1.0, false),
    ])
    .width(Length::Fixed(area.w))
    .height(Length::Fixed(area.h))
    .style(move |_| container::Style {
        background: Some(Background::Color(surface)),
        border: Border {
            radius: ui::tokens::R_CARD.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .padding(Padding::ZERO)
    .into()
}
