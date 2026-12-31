//! The drawer's list of the commands that ran in its shell.

use crate::app::drawer::commands::{Commands, Run};
use crate::app::drawer::DrawerMsg;
use crate::app::{App, Msg};
use crate::term_blocks::format_duration;
use crate::ui::{self, icons, Ink, Kind, Lead, Look, Role, Tone};
use iced::widget::{column, container, row, Column};
use iced::{Alignment, Element, Length};

pub(super) fn filter_id() -> iced::widget::Id {
    iced::widget::Id::new("drawer-commands-filter")
}

pub(super) fn list<'a>(
    app: &'a App,
    look: &Look,
    pane: usize,
    commands: &'a Commands,
) -> Element<'a, Msg> {
    let filter = ui::field(look, "Filter commands or output", commands.filter.clone())
        .search()
        .id(filter_id())
        .on_input(move |text| Msg::Drawer(DrawerMsg::Filter(pane, text)));
    let fold = if commands.all_folded() {
        "Expand all"
    } else {
        "Collapse all"
    };
    let tools = row![
        container(filter).width(Length::Fill),
        ui::btn(look, Kind::Ghost, fold)
            .size(ui::Size::Sm)
            .on_press_maybe(
                (!commands.runs.is_empty()).then_some(Msg::Drawer(DrawerMsg::FoldAll(pane)))
            ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    let shown = commands.shown();
    let mut rows = Column::new().spacing(ui::tokens::SP1);
    if shown.is_empty() {
        let text = if commands.request.is_some() {
            "Reading the shell's history…"
        } else if commands.runs.is_empty() {
            crate::system_words::on(
                "Completed commands from PowerShell, bash or zsh will appear here.",
                "Completed commands from zsh or bash will appear here.",
            )
        } else {
            "No matching commands or output."
        };
        rows = rows.push(ui::empty_line(look, text));
    }
    let searching = !commands.filter.trim().is_empty();
    for (at, run, output) in shown {
        let open = searching || !commands.folded.contains(&at);
        rows = rows.push(head(app, look, (pane, at), run, open));
        if open {
            let text = if output.trim().is_empty() {
                "No output".to_owned()
            } else {
                output
            };
            rows = rows.push(
                container(ui::mono_block(look, Ink::Text2, text)).padding([0.0, ui::tokens::SP5]),
            );
        }
    }
    column![tools, ui::scroll(look, rows)]
        .spacing(ui::tokens::SP2)
        .padding(ui::tokens::SP2)
        .into()
}

fn head<'a>(
    app: &'a App,
    look: &Look,
    (pane, at): (usize, usize),
    run: &Run,
    open: bool,
) -> Element<'a, Msg> {
    let chevron = if open {
        icons::CHEVRON_DOWN
    } else {
        icons::CHEVRON_RIGHT
    };
    let mut row = ui::list_row(look, run.command.clone())
        .dense(app.settings.more.compact_inventory)
        .lead(Lead::Icon(chevron))
        .on_press(Msg::Drawer(DrawerMsg::Fold(pane, at)));
    if let Some(code) = run.exit {
        let (tone, label) = if run.failed() {
            (Tone::Error, format!("Exit {code}"))
        } else {
            (Tone::Muted, "✓".to_owned())
        };
        row = row.trailing(ui::chip(look, tone, label).size(ui::ChipSize::Sm));
    }
    if let Some(took) = run.duration_ms {
        row = row.trailing(ui::tc(
            look,
            Role::Caption,
            Ink::Text3,
            format_duration(took),
        ));
    }
    row.into()
}
