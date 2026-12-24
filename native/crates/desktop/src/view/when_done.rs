//! The "when done" rule on screen: the session menu's entry and its dialog.

use crate::app::when_done::{RuleDialog, RuleMsg};
use crate::app::{App, Msg};
use crate::ui::{self, Ink, Kind, Lead, Look, Role};
use crate::when_done::RulePass;
use dawsha_core::ids::SessionId;
use iced::widget::{column, row, Column, Space};
use iced::{Alignment, Element, Length};

const WIDTH: f32 = 400.0;
const LIST_HEIGHT: f32 = 240.0;
const TRIES_WIDTH: f32 = 64.0;
/// The most characters of a session's name the dialog's title shows.
const NAME_SHOWN: usize = 28;

fn rule_msg(message: RuleMsg) -> Msg {
    Msg::WhenDone(message)
}

/// The session menu's entry.
pub(super) fn menu_item<'a>(look: &Look, session: u64) -> Element<'a, Msg> {
    let open = rule_msg(RuleMsg::Open(SessionId(session)));
    ui::menu_item(look, Lead::None, "When done…", None, false, Some(open))
}

/// The open rule dialog.
pub(super) fn layer<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let dialog = app.when_done.dialog.as_ref()?;
    Some(ui::dialog_layer(
        look,
        ui::dialog_card(look, WIDTH, body(look, dialog).spacing(ui::tokens::SP3)),
    ))
}

fn actions<'a>(buttons: Vec<Element<'a, Msg>>) -> Element<'a, Msg> {
    let mut bar = row![Space::new().width(Length::Fill)].spacing(ui::tokens::SP2);
    for button in buttons {
        bar = bar.push(button);
    }
    bar.into()
}

fn heading<'a>(look: &Look, name: &str) -> Element<'a, Msg> {
    let short = ui::fit_text(name, NAME_SHOWN);
    let title = ui::t(look, Role::SectionTitle, format!("When “{short}” is done"));
    if short == name {
        return title.into();
    }
    ui::tip_on(look, title, name)
}

fn commands_list<'a>(look: &Look, dialog: &RuleDialog) -> Element<'a, Msg> {
    match dialog.commands.as_deref() {
        None => ui::empty_line(look, "Reading the run commands."),
        Some([]) => ui::empty_line(
            look,
            "This project has no run commands yet. Add some from the Run panel in Files.",
        ),
        Some(commands) => {
            let mut list = Column::new().spacing(ui::tokens::SP2).width(Length::Fill);
            for (id, words) in commands {
                let id = id.clone();
                let checked = dialog.picked.contains(&id);
                list = list.push(ui::check(look, words.clone(), checked, move |on| {
                    rule_msg(RuleMsg::Pick(id.clone(), on))
                }));
            }
            ui::scroll_fit(look, list, LIST_HEIGHT)
        }
    }
}

fn body<'a>(look: &Look, dialog: &RuleDialog) -> Column<'a, Msg> {
    let quiet = |words: &'static str| ui::tc(look, Role::Secondary, Ink::Text2, words);
    let count = ui::field(look, "", dialog.tries.clone())
        .width(Length::Fixed(TRIES_WIDTH))
        .on_input(|typed| rule_msg(RuleMsg::Tries(typed)));
    let choices = vec![
        ui::Choice::new(RulePass::Nothing.id(), "Do nothing"),
        ui::Choice::new(RulePass::Commit.id(), "Ask the agent to commit"),
        ui::Choice::new(RulePass::Notify.id(), "Notify me"),
    ];
    let ready = dialog.commands.as_ref().is_some_and(|all| !all.is_empty());
    let mut buttons = Vec::new();
    if dialog.existing {
        buttons.push(
            ui::btn(look, Kind::Ghost, "Turn off")
                .on_press(rule_msg(RuleMsg::Off))
                .into(),
        );
    }
    buttons.push(
        ui::btn(look, Kind::Default, "Cancel")
            .on_press(rule_msg(RuleMsg::Cancel))
            .into(),
    );
    buttons.push(
        ui::btn(look, Kind::Primary, "Save")
            .on_press_maybe(ready.then(|| rule_msg(RuleMsg::Save)))
            .into(),
    );
    column![
        heading(look, &dialog.title),
        ui::t(
            look,
            Role::Secondary,
            "Run these in the session's folder after each finished turn."
        ),
        commands_list(look, dialog),
        row![
            quiet("If they fail, send the output back up to"),
            count,
            quiet("times"),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center),
        row![
            quiet("If they pass"),
            ui::picker(look, choices, dialog.on_pass.id(), |id| rule_msg(
                RuleMsg::Pass(id)
            )),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center),
        ui::tc(
            look,
            Role::Caption,
            Ink::Text3,
            "Typing in the session stops this until its next finished turn."
        ),
        actions(buttons),
    ]
}
