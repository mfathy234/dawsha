//! The board's Activity and Shared state tabs, and the question asked before an action.

use super::missions_details::when;
use crate::app::Msg;
use crate::missions_ui::gate::{Ask, Effect};
use crate::theme::Palette;
use crate::ui::{self, mission as parts, Look, Role};
use dawsha_missions::engine::Command;
use dawsha_missions::view::MissionView;
use iced::widget::{column, container, row};
use iced::{Element, Padding};

pub(super) fn activity<'a>(m: &MissionView, look: &Look) -> Element<'a, Msg> {
    let mut list = column![];
    for event in &m.events {
        list = list.push(parts::entry(
            look,
            vec![
                ui::t(look, Role::MonoSm, when(event.at)).into(),
                ui::t(look, Role::Body, event.action.clone()).into(),
            ],
        ));
    }
    list.into()
}

pub(super) fn shared_state<'a>(m: &MissionView, look: &Look) -> Element<'a, Msg> {
    let mut content = column![
        container(ui::wizard::heading(look, "Constraints")).padding(Padding {
            top: ui::tokens::SP3,
            ..Padding::ZERO
        }),
        ui::wizard::hint(look, m.plan.constraints.clone()),
    ]
    .spacing(ui::tokens::SP2);
    if let Some(bases) = &m.plan.bases {
        for (repo, sha) in bases {
            content = content.push(parts::entry(
                look,
                vec![
                    ui::t(look, Role::Body, repo.clone()).into(),
                    ui::t(look, Role::MonoSm, sha.clone()).into(),
                ],
            ));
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
            .map_or_else(String::new, |t| t.id.clone());
        content = content.push(parts::entry(
            look,
            vec![
                row![parts::tag(look, id, Some(Msg::SelectMissionTask(i)))].into(),
                ui::t(
                    look,
                    Role::MonoSm,
                    task.checkpoint.clone().unwrap_or_default(),
                )
                .into(),
                ui::wizard::hint(look, task.summary.clone().unwrap_or_default()),
            ],
        ));
    }
    content.into()
}

pub(super) fn ask_dialog(ask: &Ask, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    if ask.effect == Effect::Command(Command::Abort) {
        return ui::confirm(
            &look,
            ui::Verb::Abort,
            "mission",
            &ask.title,
            &ask.body,
            Msg::ConfirmMissionAsk,
            Msg::CancelMissionAsk,
        );
    }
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
        ui::btn(&look, ui::Kind::Ghost, "Cancel")
            .on_press(Msg::CancelMissionAsk)
            .into(),
        ui::btn(&look, confirm_kind, ask.label.clone())
            .on_press(Msg::ConfirmMissionAsk)
            .into(),
    ];
    ui::dialog_frame(&look, ask.title.clone(), body.into(), actions)
}
