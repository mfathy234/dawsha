//! The strip above the box: how much background work the session has, opening to what each piece is and how it goes.

use crate::app::{App, DockMsg, Msg};
use crate::chat_compose::{elapsed, summary, Work, WorkStatus};
use crate::ui::{self, icons, Ink, Look, Role};
use iced::alignment::Alignment;
use iced::widget::{column, container, responsive, row, Column};
use iced::{Element, Length};

const LIST_HEIGHT: f32 = 200.0;

/// `thin` is the head beside the plan in a low pane: a short name and how much there is.
pub(super) fn strip(app: &App, look: &Look, thin: bool) -> Option<Element<'static, Msg>> {
    let compose = &app.chat.compose;
    if compose.background.is_empty() {
        return None;
    }
    let open = compose.background_open;
    let (name, about) = if thin {
        let count = compose.background.len().to_string();
        (
            "Background",
            ui::line(look, Role::MonoSm, Ink::Text2, count).into(),
        )
    } else {
        (
            "Background work",
            counts(look, summary(&compose.background)),
        )
    };
    let head = row![
        ui::icon(
            if open {
                icons::CHEVRON_DOWN
            } else {
                icons::CHEVRON_RIGHT
            },
            look.p.text3
        ),
        ui::line(look, Role::Label, Ink::Text, name),
        about,
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    let head = ui::press_row(
        look,
        container(head).padding(if thin {
            ui::tokens::SP1
        } else {
            ui::tokens::SP2
        }),
        false,
        Msg::Dock(DockMsg::ToggleWork),
    );
    if !open {
        return Some(head);
    }
    let now = chrono::Utc::now().timestamp_millis();
    let mut list = Column::new().spacing(ui::tokens::SP_H);
    for work in compose.background.iter().rev() {
        let shown = compose.background_shown.contains(&work.id);
        list = list.push(line(look, work, now));
        if shown {
            let report = if work.report.is_empty() {
                "No report was recorded.".to_string()
            } else {
                work.report.clone()
            };
            list = list.push(
                container(ui::tc(look, Role::Secondary, Ink::Text2, report))
                    .padding([ui::tokens::SP1, ui::tokens::SP5]),
            );
        }
    }
    Some(column![head, ui::scroll_fit(look, list, LIST_HEIGHT)].into())
}

/// The counts at the right of the head, cut with "…" in a pane too narrow for all of them.
fn counts(look: &Look, summary: String) -> Element<'static, Msg> {
    let look = *look;
    responsive(move |size| {
        let shown = ui::fit_width(&summary, size.width, Role::MonoSm, None);
        container(ui::line(&look, Role::MonoSm, Ink::Text2, shown))
            .align_right(Length::Fill)
            .into()
    })
    .height(Length::Fixed(Role::MonoSm.metrics().1))
    .into()
}

fn line(look: &Look, work: &Work, now: i64) -> Element<'static, Msg> {
    let time = if work.started_at == 0 {
        String::new()
    } else {
        elapsed(work.finished_at.unwrap_or(now) - work.started_at)
    };
    let ink = match work.status {
        WorkStatus::Failed => Ink::Danger,
        _ => Ink::Text3,
    };
    let face = row![
        container(ui::fit_line(
            look,
            Role::Secondary,
            Ink::Text,
            ui::isolate(&work.title)
        ))
        .width(Length::Fill),
        ui::tc(look, Role::Caption, Ink::Text3, work.kind.clone()),
        ui::tc(look, Role::MonoSm, Ink::Text3, time),
        ui::tc(look, Role::Caption, ink, work.status.words()),
    ]
    .spacing(ui::tokens::SP3)
    .align_y(Alignment::Center);
    ui::press_row(
        look,
        container(face).padding(ui::tokens::SP2),
        false,
        Msg::Dock(DockMsg::ShowWork(work.id.clone())),
    )
}
