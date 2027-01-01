//! The "Bring everything over from Dawsha 1" dialog, in the frame of the settings import.

use crate::app::Msg;
use crate::data_import::{count_words, Dialog, ImportMsg};
use crate::theme::Palette;
use crate::ui::tokens::{SP1, SP2, SP3, SP4};
use crate::ui::{self, Ink, Kind, Look, Role};
use dawsha_migrate::{Kind as Store, Scan};
use iced::widget::{column, Column};
use iced::{Element, Length};

/// The tallest the list gets before it scrolls.
const LIST_HEIGHT: f32 = 400.0;

fn send(message: ImportMsg) -> Msg {
    Msg::DataImport(Box::new(message))
}

fn act<'a>(look: &Look, kind: Kind, label: &'static str, on: ImportMsg) -> Element<'a, Msg> {
    ui::btn(look, kind, label).on_press(send(on)).into()
}

fn lines<'a>(look: &Look, ink: Ink, lines: &[String]) -> Column<'a, Msg> {
    lines.iter().fold(Column::new().spacing(SP1), |list, line| {
        list.push(ui::tc(look, Role::Secondary, ink, line.clone()))
    })
}

fn section<'a>(look: &Look, title: &'static str, rows: &[String]) -> Element<'a, Msg> {
    column![
        ui::tc(look, Role::Label, Ink::Text, title),
        lines(look, Ink::Text2, rows)
    ]
    .spacing(SP1)
    .into()
}

fn scrolled<'a>(look: &Look, body: Column<'a, Msg>) -> Element<'a, Msg> {
    ui::scroll_fit(
        look,
        body.width(Length::Fill)
            .padding(iced::Padding::ZERO.right(SP4)),
        LIST_HEIGHT,
    )
}

fn found<'a>(look: &Look, scan: &Scan, ticked: &[Store]) -> Element<'a, Msg> {
    let mut body = Column::new().spacing(SP3);
    if scan.running {
        body = body.push(ui::tc(
            look,
            Role::Secondary,
            Ink::Text2,
            "Dawsha is open, so what is copied may be a moment old. Close it first to be sure.",
        ));
    }
    let mut boxes = Column::new().spacing(SP2);
    for item in &scan.items {
        let kind = item.kind;
        boxes = boxes.push(match &item.skipped {
            Some(why) => Element::from(
                column![
                    ui::check_maybe::<Msg>(look, kind.label(), false, None),
                    ui::tc(look, Role::Secondary, Ink::Danger, why.clone()),
                ]
                .spacing(SP1),
            ),
            None => ui::check(
                look,
                format!("{} · {}", kind.label(), count_words(kind, item.count)),
                ticked.contains(&kind),
                move |on| send(ImportMsg::Tick(kind, on)),
            ),
        });
    }
    body = body.push(boxes);
    if !scan.cannot.is_empty() {
        body = body.push(section(look, "Does not come over", &scan.cannot));
    }
    body = body.push(ui::tc(
        look,
        Role::Secondary,
        Ink::Text3,
        "Dawsha's own files are only read. What is already here stays. Recordings, accounts, usage history and project HTTP collections are already shared.",
    ));
    scrolled(look, body)
}

fn ask_remove<'a>(look: &Look, name: &str) -> Element<'a, Msg> {
    let data = [
        "Its data folder, %APPDATA%\\Dawsha, so Dawsha 1 can be installed again.".to_string(),
        "Recordings, accounts, usage history and HTTP collections keep working here.".to_string(),
    ];
    let lost = [
        "Saved database passwords and queries, DevOps tokens, encryption keys, clipboard history and paired phones. They stay in that folder, and only Dawsha 1 can read them.".to_string(),
        "The dawsha command goes too. Here it is dawsha-native, turned on in Settings, General.".to_string(),
    ];
    let body = Column::new()
        .spacing(SP3)
        .push(ui::t(
            look,
            Role::Body,
            format!("{name} and its shortcuts are removed by its own uninstaller."),
        ))
        .push(section(look, "Stays", &data))
        .push(section(look, "Not in Dawsha 2", &lost));
    scrolled(look, body)
}

fn ask_close<'a>(look: &Look, name: &str) -> Element<'a, Msg> {
    Column::new()
        .spacing(SP3)
        .push(ui::t(
            look,
            Role::Body,
            format!("Dawsha 2 takes its place, but {name} is still open. Sessions that run in it end when it closes."),
        ))
        .push(ui::t(
            look,
            Role::Body,
            "Its data folder stays, so you can still bring everything over from Settings, Import. Its shortcuts on the desktop and the taskbar open this app afterwards.",
        ))
        .into()
}

pub(super) fn data_import_dialog(
    dialog: &Dialog,
    installed: bool,
    p: Palette,
) -> Element<'static, Msg> {
    let look = Look::new(p);
    let close = |label| act(&look, Kind::Ghost, label, ImportMsg::Close);
    let words = |text: &str| Element::from(ui::t(&look, Role::Body, text.to_string()));
    let (title, body, actions): (&str, Element<'static, Msg>, Vec<Element<'static, Msg>>) =
        match dialog {
            Dialog::Looking => (
                "Bring everything over from Dawsha 1",
                words("Looking at what Dawsha has…"),
                vec![close("Cancel")],
            ),
            Dialog::Found {
                scan,
                ticked,
                can_undo,
            } => {
                let mut actions = vec![close("Cancel")];
                if *can_undo {
                    actions.push(act(
                        &look,
                        Kind::Default,
                        "Undo last import",
                        ImportMsg::AskUndo,
                    ));
                }
                if scan.is_empty() {
                    (
                        "Bring everything over from Dawsha 1",
                        words(crate::system_words::on("Nothing from Dawsha 1 was found on this PC.", "Nothing from Dawsha 1 was found on this Mac.")),
                        if *can_undo {
                            actions
                        } else {
                            vec![act(&look, Kind::Primary, "Close", ImportMsg::Close)]
                        },
                    )
                } else {
                    actions.push(
                        ui::btn(&look, Kind::Primary, "Bring over")
                            .on_press_maybe((!ticked.is_empty()).then(|| send(ImportMsg::Start)))
                            .into(),
                    );
                    (
                        "Bring everything over from Dawsha 1",
                        found(&look, scan, ticked),
                        actions,
                    )
                }
            }
            Dialog::Copying => (
                "Bring everything over from Dawsha 1",
                words("Copying and checking…"),
                Vec::new(),
            ),
            Dialog::Done { outcome, running } => {
                let mut body = Column::new().spacing(SP3);
                if outcome.lines.is_empty() {
                    body = body.push(words("Nothing new to bring over."));
                } else {
                    body = body.push(section(&look, "Brought over", &outcome.lines));
                }
                if !outcome.notes.is_empty() {
                    body = body.push(section(&look, "Left as it was, or to do by hand", &outcome.notes));
                }
                if *running {
                    body = body.push(words("Dawsha was open, so some of this may be a moment old."));
                }
                let mut actions = Vec::new();
                if outcome.backup.is_some() {
                    body = body.push(ui::tc(
                        &look,
                        Role::Secondary,
                        Ink::Text3,
                        "Changed files were copied to the backups folder first. Close and open Dawsha again to see breakpoints and file history.",
                    ));
                    actions.push(act(&look, Kind::Default, "Undo import", ImportMsg::AskUndo));
                }
                if installed {
                    actions.push(act(
                        &look,
                        Kind::Default,
                        "Remove Dawsha 1",
                        ImportMsg::AskRemove,
                    ));
                }
                actions.push(act(&look, Kind::Primary, "Done", ImportMsg::Close));
                ("Import finished", scrolled(&look, body), actions)
            }
            Dialog::AskUndo(files) => (
                "Undo the import?",
                scrolled(
                    &look,
                    Column::new()
                        .spacing(SP3)
                        .push(words("These go back to how they were before the import. Changes made to them since then leave the app; a copy is kept in the backups folder."))
                        .push(lines(&look, Ink::Text2, files)),
                ),
                vec![
                    close("Cancel"),
                    act(&look, Kind::Danger, "Undo import", ImportMsg::Undo),
                ],
            ),
            Dialog::Undone(undone) => {
                let mut body = Column::new()
                    .spacing(SP3)
                    .push(words("Everything is as it was before the import."));
                if let Some(kept) = &undone.kept {
                    body = body.push(ui::tc(
                        &look,
                        Role::Secondary,
                        Ink::Text3,
                        format!("Later changes were kept in {}", kept.display()),
                    ));
                }
                body = body.push(lines(&look, Ink::Text2, &undone.notes));
                (
                    "Import undone",
                    body.into(),
                    vec![act(&look, Kind::Primary, "Done", ImportMsg::Close)],
                )
            }
            Dialog::AskRemove(name) => {
                return ui::dialog_layer(
                    &look,
                    ui::dialog_frame(
                        &look,
                        format!("Remove {name}?"),
                        ask_remove(&look, name),
                        vec![
                            close("Cancel"),
                            ui::btn(&look, Kind::Danger, format!("Remove {name}"))
                                .on_press(send(ImportMsg::Remove))
                                .into(),
                        ],
                    ),
                )
            }
            Dialog::AskClose(name) => {
                return ui::dialog_layer(
                    &look,
                    ui::dialog_frame(
                        &look,
                        format!("Remove {name}?"),
                        ask_close(&look, name),
                        vec![
                            act(&look, Kind::Default, "Keep both", ImportMsg::KeepBoth),
                            ui::btn(&look, Kind::Danger, format!("Close and remove {name}"))
                                .on_press(send(ImportMsg::Remove))
                                .into(),
                        ],
                    ),
                )
            }
            Dialog::Removing(name) => (
                "Removing Dawsha 1",
                Element::from(ui::t(
                    &look,
                    Role::Body,
                    format!("Waiting for the uninstaller of {name}…"),
                )),
                Vec::new(),
            ),
            Dialog::Removed { name, note } => {
                let mut body = Column::new().spacing(SP3).push(ui::t(
                    &look,
                    Role::Body,
                    format!("{name} is removed. Its data folder is still there."),
                ));
                if let Some(note) = note {
                    body = body.push(ui::tc(&look, Role::Secondary, Ink::Danger, note.clone()));
                }
                (
                    "Dawsha 1 removed",
                    body.into(),
                    vec![act(&look, Kind::Primary, "Done", ImportMsg::Close)],
                )
            }
            Dialog::NotRemoved(why) => (
                "Dawsha 1 was not removed",
                Element::from(ui::tc(&look, Role::Body, Ink::Danger, why.clone())),
                vec![act(&look, Kind::Primary, "Close", ImportMsg::Close)],
            ),
            Dialog::Failed(why) => (
                "The import did not finish",
                Element::from(ui::tc(&look, Role::Body, Ink::Danger, why.clone())),
                vec![act(&look, Kind::Primary, "Close", ImportMsg::Close)],
            ),
        };
    ui::dialog_layer(&look, ui::dialog_frame(&look, title, body, actions))
}
