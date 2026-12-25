//! The form a fact is written in, and the question before facts are deleted.

use super::fact::kind_word;
use super::project_name;
use crate::app::knowledge::{Ask, Form, KnowledgeMsg, Target};
use crate::app::notebook::NotebookMsg;
use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::tokens::{SP1, SP2, SP3, SP4};
use crate::ui::{self, icons, Ink, Kind, Look, Role};
use dawsha_knowledge::{Kind as FactKind, State, BODY_MAX, TITLE_MAX};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Column, Space};
use iced::{Element, Length};

const WIDTH: f32 = 560.0;
const BODY: f32 = 96.0;
/// Letters of a fact's title on a button.
const BUTTON_NAME: usize = 28;

fn know(message: KnowledgeMsg) -> Msg {
    Msg::Knowledge(message)
}

/// The dialog's title, its sentence and the word on its main button.
fn words(target: Target) -> (&'static str, &'static str, &'static str) {
    match target {
        Target::New => (
            "Keep as knowledge",
            "Say it the way you would tell a new teammate. Short facts are found more often.",
            "Keep",
        ),
        Target::Edit(_) => (
            "Edit the fact",
            "Sessions get the new words the next time they start or search.",
            "Save",
        ),
        Target::Replace(_) => (
            "Replace the fact",
            "The old fact stays in the history, and sessions only get the new one.",
            "Replace",
        ),
    }
}

fn kinds(look: &Look, chosen: FactKind) -> Element<'static, Msg> {
    let items = FactKind::ALL
        .into_iter()
        .map(|kind| {
            ui::segment(
                kind_word(kind),
                kind == chosen,
                know(KnowledgeMsg::FormKind(kind)),
            )
        })
        .collect();
    ui::segmented(look, ui::SegStyle::Soft, true, items)
}

/// What is wrong with the form, if it cannot be kept yet.
fn refusal(form: &Form) -> Option<String> {
    let title = form.title.trim().chars().count();
    let body = form.body.text().trim().chars().count();
    if title > TITLE_MAX {
        return Some(format!(
            "The first line is {title} letters. {TITLE_MAX} fit."
        ));
    }
    (body > BODY_MAX).then(|| format!("The text is {body} letters. {BODY_MAX} fit."))
}

/// Whether the form holds more than its first line.
fn has_more(form: &Form) -> bool {
    !form.body.text().trim().is_empty() || !form.why.is_empty() || !form.files.is_empty()
}

/// The text, the reason and the files: shown once asked for, or when one of them is filled.
fn more<'a>(look: &Look, form: &'a Form) -> Column<'a, Msg> {
    column![
        ui::text_box_hinted(
            look,
            &form.body,
            "More, if it needs it",
            |action| know(KnowledgeMsg::FormBody(action)),
            BODY,
        ),
        ui::field(look, "Why it is so (optional)", form.why.clone())
            .on_input(|words| know(KnowledgeMsg::FormWhy(words))),
        ui::field(
            look,
            "Files it depends on, separated by commas (optional)",
            form.files.clone()
        )
        .mono()
        .on_input(|words| know(KnowledgeMsg::FormFiles(words))),
    ]
    .spacing(SP2)
}

fn fields<'a>(app: &App, look: &Look, form: &'a Form) -> Column<'a, Msg> {
    let mut fields = column![
        ui::field(look, "The fact, in one line", form.title.clone())
            .on_input(|words| know(KnowledgeMsg::FormTitle(words)))
            .on_submit(know(KnowledgeMsg::FormSave)),
        kinds(look, form.kind),
    ]
    .spacing(SP2);
    if !matches!(form.target, Target::Edit(_)) {
        fields = fields.push(ui::check(
            look,
            "Give it to every session when it starts",
            form.pinned,
            |on| know(KnowledgeMsg::FormPinned(on)),
        ));
    }
    if app.notebook.fact_more || has_more(form) {
        return fields.push(more(look, form));
    }
    // No padding of its own, so the word stands under the box above and over the line below.
    let face = row![
        ui::line(look, Role::Label, Ink::Text2, "More"),
        ui::icon_sized(icons::CHEVRON_DOWN, ui::tokens::ICON_SM, look.p.text2),
    ]
    .spacing(SP1)
    .align_y(Vertical::Center);
    fields.push(ui::opens(face, Msg::Notebook(NotebookMsg::FactMore(true))))
}

fn form_dialog<'a>(app: &'a App, look: &Look, form: &'a Form) -> Element<'a, Msg> {
    let (title, sentence, main) = words(form.target);
    // Saving a suggestion keeps it, and the button says so.
    let suggested = matches!(form.target, Target::Edit(id)
        if app.knowledge.row(id).is_some_and(|row| row.fact.state == State::Waiting));
    let main = if suggested { "Keep" } else { main };
    let name = project_name(app, Some(&form.project));
    let wrong = refusal(form).or_else(|| app.knowledge.error.clone());
    let ready = !form.title.trim().is_empty() && refusal(form).is_none();
    let mut body = column![
        column![
            ui::tc(look, Role::DialogTitle, Ink::Text, title),
            ui::tc(look, Role::Body, Ink::Text2, sentence),
        ]
        .spacing(SP1),
        fields(app, look, form),
        ui::line(look, Role::Secondary, Ink::Text3, format!("For {name}")),
    ]
    .spacing(SP3);
    if let Some(wrong) = wrong {
        body = body.push(ui::tc(look, Role::Body, Ink::Danger, wrong));
    }
    let buttons = row![
        Space::new().width(Length::Fill),
        ui::btn(look, Kind::Default, "Cancel").on_press(know(KnowledgeMsg::FormCancel)),
        ui::btn(look, Kind::Primary, main)
            .on_press_maybe(ready.then(|| know(KnowledgeMsg::FormSave))),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    ui::dialog_card(
        look,
        WIDTH,
        body.push(container(buttons).padding(iced::Padding::ZERO.top(SP4 - SP3))),
    )
}

/// The start of a title for a button: whole when it fits, else cut once at the end of a word.
fn short(title: &str) -> String {
    let title = title.trim();
    if title.chars().count() <= BUTTON_NAME {
        return title.to_owned();
    }
    let start: String = title.chars().take(BUTTON_NAME).collect();
    let cut = match start.rfind(char::is_whitespace) {
        Some(at) if at > 0 => start[..at].trim_end(),
        _ => start.as_str(),
    };
    format!("{cut}…")
}

fn ask_dialog(look: &Look, ask: &Ask) -> Element<'static, Msg> {
    let (yes, no) = (know(KnowledgeMsg::Confirm), know(KnowledgeMsg::CancelAsk));
    let title = match ask {
        Ask::Remove { title, .. } => {
            // The whole title is in the text; the button names it once, cut at a word.
            let text = format!("\u{200E}“{title}”\u{200E} can be restored for 30 days.");
            return ui::dialog_frame(
                look,
                "Delete this fact?",
                ui::tc(look, Role::Body, Ink::Text2, text).into(),
                vec![
                    ui::btn(look, Kind::Default, "Cancel").on_press(no).into(),
                    ui::btn(look, Kind::Danger, format!("Delete “{}”", short(title)))
                        .on_press(yes)
                        .into(),
                ],
            );
        }
        Ask::DeleteProject { .. } => "Delete this project's knowledge?",
        Ask::EmptyBin { .. } => "Delete these for good?",
    };
    let words = match ask {
        Ask::EmptyBin { name, count, .. } => {
            let facts = if *count == 1 { "fact" } else { "facts" };
            format!("The {count} deleted {facts} of {name} cannot be restored after this.")
        }
        other => other.question(),
    };
    ui::dialog_frame(
        look,
        title,
        ui::tc(look, Role::Body, Ink::Text2, words).into(),
        vec![
            ui::btn(look, Kind::Default, "Cancel").on_press(no).into(),
            ui::btn(look, Kind::Danger, ask.go_ahead())
                .on_press(yes)
                .into(),
        ],
    )
}

/// The question about a delete, else the open form, over the window.
pub(in crate::view) fn dialog(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let look = Look::new(p);
    if let Some(ask) = &app.knowledge.ask {
        return Some(ui::dialog_layer(&look, ask_dialog(&look, ask)));
    }
    let form = app.knowledge.form.as_ref()?;
    Some(ui::dialog_layer(&look, form_dialog(app, &look, form)))
}
