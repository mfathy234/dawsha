//! The session summary dialog: one block per prompt of the session.

use super::msg;
use crate::app::chat_view::summary::{Body, Summary, SummaryTurn, PAGE};
use crate::app::chat_view::ChatViewMsg;
use crate::app::Msg;
use crate::ui::{self, chat_rows, Ink, Look, Role};
use iced::alignment::Alignment;
use iced::widget::{column, container, row, Column};
use iced::{Element, Length, Size};

const WIDTH: f32 = 720.0;

pub(super) fn dialog<'a>(summary: &'a Summary, look: Look) -> Element<'a, Msg> {
    iced::widget::responsive(move |window: Size| {
        let close = msg(ChatViewMsg::SummaryClose);
        let wide = (window.width - ui::tokens::SP8 * 2.0).min(WIDTH);
        let head = row![
            column![
                ui::line(
                    &look,
                    Role::SectionTitle,
                    Ink::Text,
                    ui::isolate(&summary.title)
                ),
                ui::line(&look, Role::Secondary, Ink::Text2, counts(summary)),
            ]
            .spacing(2)
            .width(Length::Fill),
            ui::icon_btn(
                &look,
                ui::icons::CLOSE,
                "Close session summary",
                ui::IconSize::Md,
                false,
                Some(close.clone())
            ),
        ]
        .align_y(Alignment::Center);
        let list = ui::scroll_fit(&look, body(&look, summary), window.height - 200.0);
        ui::modal(
            &look,
            iced::widget::space(),
            ui::dialog_card(&look, wide, column![head, list].spacing(ui::tokens::SP3)),
            close,
        )
    })
    .into()
}

fn counts(summary: &Summary) -> String {
    let Body::Turns(turns) = &summary.body else {
        return String::new();
    };
    let mut files: Vec<&String> = turns.iter().flat_map(|turn| &turn.files).collect();
    files.sort();
    files.dedup();
    let commands: usize = turns.iter().map(|turn| turn.commands.len()).sum();
    let many = |count: usize, one: &str, more: &str| {
        format!("{count} {}", if count == 1 { one } else { more })
    };
    [
        many(turns.len(), "turn", "turns"),
        many(files.len(), "file changed", "files changed"),
        many(commands, "command", "commands"),
    ]
    .join(" \u{b7} ")
}

fn body(look: &Look, summary: &Summary) -> Element<'static, Msg> {
    let turns = match &summary.body {
        Body::Reading => return ui::empty_line(look, "Reading the session\u{2026}"),
        Body::Note(note) => return ui::empty_line(look, *note),
        Body::Turns(turns) => turns,
    };
    let hidden = turns.len().saturating_sub(summary.shown);
    let mut list = Column::new().spacing(ui::tokens::SP3).width(Length::Fill);
    if hidden > 0 {
        let label = format!("Show {} earlier ({hidden} not shown)", hidden.min(PAGE));
        list = list.push(chat_rows::text_link(
            look,
            label,
            msg(ChatViewMsg::SummaryEarlier),
        ));
    }
    for turn in &turns[hidden..] {
        list = list.push(chat_rows::thread_block(look, entry(look, turn)));
    }
    list.into()
}

fn entry(look: &Look, turn: &SummaryTurn) -> Element<'static, Msg> {
    let mut body = Column::new().spacing(ui::tokens::SP1).width(Length::Fill);
    if !turn.prompt.is_empty() {
        body = body.push(ui::t(look, Role::Label, ui::isolate(&turn.prompt)));
    }
    if !turn.gist.is_empty() {
        let gist = ui::isolate(&turn.gist);
        body = body.push(ui::tc(look, Role::Body, Ink::Text2, gist));
    }
    let short = |path: &String| {
        let parts: Vec<&str> = path.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
        parts[parts.len().saturating_sub(2)..].join("/")
    };
    let files: Vec<String> = turn.files.iter().map(short).collect();
    for (label, items, ink) in [
        ("Changed", files, Ink::Text),
        ("Ran", turn.commands.clone(), Ink::Text2),
    ] {
        if items.is_empty() {
            continue;
        }
        let mut lines = Column::new().width(Length::Fill);
        for item in items {
            lines = lines.push(ui::fill_line(look, Role::MonoSm, ink, ui::ltr(&item)));
        }
        body = body.push(
            row![
                container(ui::line(look, Role::Secondary, Ink::Text2, label)).width(64),
                lines
            ]
            .spacing(ui::tokens::SP2),
        );
    }
    body.into()
}
