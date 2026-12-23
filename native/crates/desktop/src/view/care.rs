//! Session care on screen: the session menu's entries, the sidebar's Snoozed fold and the three dialogs.

use crate::app::care::{CareDialog, CareMsg};
use crate::app::{App, Msg};
use crate::care::{RulePass, SnoozeChoice, NOTE_MAX};
use crate::ui::{self, Ink, Kind, Lead, Look, Role};
use dawsha_core::ids::SessionId;
use iced::widget::{column, container, row, Column, Space};
use iced::{Alignment, Element, Length, Padding};

const WIDTH: f32 = 400.0;
const LIST_HEIGHT: f32 = 280.0;
const TRIES_WIDTH: f32 = 64.0;

fn care(message: CareMsg) -> Msg {
    Msg::Care(message)
}

/// The session menu's care entries.
pub(super) fn menu_items<'a>(look: &Look, session: u64) -> Vec<Element<'a, Msg>> {
    let session = SessionId(session);
    [
        ("Add note…", CareMsg::Note(session)),
        ("Snooze…", CareMsg::Snooze(session)),
        ("When done…", CareMsg::Rule(session)),
    ]
    .into_iter()
    .map(|(label, message)| {
        ui::menu_item(look, Lead::None, label, None, false, Some(care(message)))
    })
    .collect()
}

/// "Next: …" for a session with a note.
pub(super) fn note_line(app: &App, index: usize) -> Option<String> {
    let note = app.care_of(index)?.note.as_ref()?;
    Some(format!("Next: {}", note.text))
}

/// The head of the Snoozed fold.
pub(super) fn snoozed_head<'a>(look: &Look, count: usize) -> Element<'a, Msg> {
    ui::btn(look, Kind::Ghost, format!("Snoozed ({count})"))
        .size(ui::Size::Sm)
        .on_press(care(CareMsg::FoldSnoozed))
        .into()
}

/// One snoozed session, when it comes back and a way to wake it now.
pub(super) fn snoozed_row<'a>(app: &App, look: &Look, index: usize) -> Element<'a, Msg> {
    let Some(pane) = app.panes.get(index) else {
        return Space::new().into();
    };
    let until = app
        .care_of(index)
        .and_then(|held| held.snooze.as_ref())
        .map(|snooze| snooze.label.clone())
        .unwrap_or_default();
    let name = ui::frame::cut_line(look, Role::Secondary, Ink::Text2, pane.name.clone());
    let wake = ui::btn(look, Kind::Ghost, "Wake")
        .size(ui::Size::Xs)
        .on_press(care(CareMsg::Wake(pane.snapshot.session)));
    row![
        container(name).width(Length::Fill).clip(true),
        ui::line(look, Role::Caption, Ink::Text3, until),
        wake,
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center)
    .height(Length::Fill)
    .padding(Padding::from([0.0, ui::tokens::SP3]))
    .into()
}

/// The open dialog of session care.
pub(super) fn layer<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let body = match app.care.dialog.as_ref()? {
        CareDialog::Note {
            title,
            text,
            written,
            ..
        } => note(look, title, text, written.as_deref()),
        CareDialog::Snooze { title, checks, .. } => snooze(look, title, *checks),
        CareDialog::Rule {
            title,
            commands,
            picked,
            tries,
            on_pass,
            existing,
            ..
        } => {
            let list = commands_list(look, commands.as_deref(), picked);
            let ready = commands.as_ref().is_some_and(|all| !all.is_empty());
            rule(look, title, list, tries, *on_pass, *existing, ready)
        }
    };
    Some(ui::dialog_layer(
        look,
        ui::dialog_card(look, WIDTH, body.spacing(ui::tokens::SP3)),
    ))
}

fn cancel<'a>(look: &Look) -> Element<'a, Msg> {
    ui::btn(look, Kind::Default, "Cancel")
        .on_press(care(CareMsg::Cancel))
        .into()
}

fn actions<'a>(buttons: Vec<Element<'a, Msg>>) -> Element<'a, Msg> {
    let mut bar = row![Space::new().width(Length::Fill)].spacing(ui::tokens::SP2);
    for button in buttons {
        bar = bar.push(button);
    }
    bar.into()
}

fn note<'a>(look: &Look, title: &str, text: &str, written: Option<&str>) -> Column<'a, Msg> {
    let heading = if written.is_some() {
        "Edit note"
    } else {
        "Add note"
    };
    let hint = written.map_or_else(
        || "Shown as \"Next: …\" in the session's tooltip.".to_string(),
        |when| format!("Written {when}. Clear the text to remove it."),
    );
    let long = text.chars().count() > NOTE_MAX;
    let field = ui::field(look, "", text.to_string())
        .label(format!("Next step for {title}"))
        .help(hint)
        .error(long.then(|| format!("Use at most {NOTE_MAX} characters.")))
        .on_input(|typed| care(CareMsg::NoteText(typed)))
        .on_submit(care(CareMsg::NoteSave));
    let save = ui::btn(look, Kind::Primary, "Save")
        .on_press_maybe((!long).then(|| care(CareMsg::NoteSave)));
    column![
        ui::t(look, Role::SectionTitle, heading),
        field,
        actions(vec![cancel(look), save.into()]),
    ]
}

fn snooze<'a>(look: &Look, title: &str, checks: bool) -> Column<'a, Msg> {
    let mut choices = Column::new();
    for choice in [
        SnoozeChoice::Hour,
        SnoozeChoice::Tomorrow,
        SnoozeChoice::Checks,
        SnoozeChoice::Needs,
    ] {
        if choice != SnoozeChoice::Checks || checks {
            choices = choices.push(ui::menu_item(
                look,
                Lead::None,
                choice.label(),
                None,
                false,
                Some(care(CareMsg::SnoozePick(choice))),
            ));
        }
    }
    column![
        ui::t(look, Role::SectionTitle, format!("Snooze {title}")),
        ui::t(
            look,
            Role::Secondary,
            "It leaves the tabs and the sidebar, and comes back by itself. It comes back early if it needs you."
        ),
        choices,
        actions(vec![cancel(look)]),
    ]
}

fn commands_list<'a>(
    look: &Look,
    commands: Option<&[(String, String)]>,
    picked: &std::collections::BTreeSet<String>,
) -> Element<'a, Msg> {
    match commands {
        None => ui::empty_line(look, "Reading the run commands."),
        Some([]) => ui::empty_line(
            look,
            "This project has no run commands yet. Add some from the Run panel in Files.",
        ),
        Some(commands) => {
            let mut list = Column::new().spacing(ui::tokens::SP2);
            for (id, words) in commands {
                let id = id.clone();
                let checked = picked.contains(&id);
                list = list.push(ui::check(look, words.clone(), checked, move |on| {
                    care(CareMsg::Pick(id.clone(), on))
                }));
            }
            ui::scroll_fit(look, list, LIST_HEIGHT)
        }
    }
}

fn rule<'a>(
    look: &Look,
    title: &str,
    list: Element<'a, Msg>,
    tries: &str,
    on_pass: RulePass,
    existing: bool,
    ready: bool,
) -> Column<'a, Msg> {
    let quiet = |words: &'static str| ui::tc(look, Role::Secondary, Ink::Text2, words);
    let count = ui::field(look, "", tries.to_string())
        .width(Length::Fixed(TRIES_WIDTH))
        .on_input(|typed| care(CareMsg::Tries(typed)));
    let choices = vec![
        ui::Choice::new(RulePass::Nothing.id(), "Do nothing"),
        ui::Choice::new(RulePass::Commit.id(), "Ask the agent to commit"),
        ui::Choice::new(RulePass::Notify.id(), "Notify me"),
    ];
    let mut buttons = Vec::new();
    if existing {
        buttons.push(
            ui::btn(look, Kind::Ghost, "Turn off")
                .on_press(care(CareMsg::RuleOff))
                .into(),
        );
    }
    buttons.push(cancel(look));
    buttons.push(
        ui::btn(look, Kind::Primary, "Save")
            .on_press_maybe(ready.then(|| care(CareMsg::RuleSave)))
            .into(),
    );
    column![
        ui::t(look, Role::SectionTitle, format!("When {title} is done")),
        ui::t(
            look,
            Role::Secondary,
            "Run these in the session's folder after each finished turn."
        ),
        list,
        row![
            quiet("If they fail, send the output back up to"),
            count,
            quiet("times"),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center),
        row![
            quiet("If they pass"),
            ui::picker(look, choices, on_pass.id(), |id| care(CareMsg::Pass(id))),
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
