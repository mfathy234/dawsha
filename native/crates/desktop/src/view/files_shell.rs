//! The side editor group and the questions asked before several files change.

use crate::app::files::replace::{changed_lines, unsaved_targets};
use crate::app::files::shell::unsaved_paths;
use crate::app::Msg;
use crate::files_shell::{ReplaceStep, ShellMsg, Split, TreeQuestion};
use crate::files_ui::{FilesMsg, FilesState};
use crate::theme::Palette;
use crate::ui::code_editor::{code_editor, Event};
use crate::ui::{self, IconSize, Ink, Kind, Look, Role};
use dawsha_files::{name_of, EntryKind, ReplacePreview};
use iced::widget::{column, container, responsive, row, Space};
use iced::{Element, Length};

const LISTED: usize = 8;
const PREVIEW_LINES: usize = 200;
const HEAD: f32 = 32.0;
const DIRTY: f32 = 16.0;

fn shell(message: ShellMsg) -> Msg {
    Msg::Files(FilesMsg::Shell(message))
}

fn plural(count: usize, word: &str) -> String {
    if count == 1 {
        format!("{count} {word}")
    } else if word.ends_with("ch") {
        format!("{count} {word}es")
    } else {
        format!("{count} {word}s")
    }
}

/// The two editor groups side by side; `main` is the one with the keyboard.
pub(super) fn split<'a>(
    state: &'a FilesState,
    split: &'a Split,
    main: Element<'a, Msg>,
    p: Palette,
    options: super::files_editor::Options,
) -> Element<'a, Msg> {
    let look = Look::new(p);
    let Some(path) = state.active_path() else {
        return main;
    };
    let other: Element<'a, Msg> = match state.editors.get(&split.other) {
        Some(document) => code_editor(
            document.editor.buffer(),
            &split.selections,
            &split.view,
            document.language,
            p,
            options.dark,
            options.font_size,
            |event: Event| shell(ShellMsg::Side(event)),
        )
        .wrap(options.wrap)
        .tab(document.indent_rules.tab_size)
        .into(),
        None => ui::empty_line(&look, "This file is not open for editing."),
    };
    let focused = group(&look, state, path, split.focused_right, main);
    let other = group(&look, state, &split.other, !split.focused_right, other);
    let (left, right) = if split.focused_right {
        (other, focused)
    } else {
        (focused, other)
    };
    row![left, ui::seam_v(&look), right]
        .height(Length::Fill)
        .into()
}

/// A group's file name, cut to the room so the group's own buttons stay in view.
fn group_name<'a>(look: Look, name: String, dirty: bool) -> Element<'a, Msg> {
    responsive(move |size| {
        let room = size.width - if dirty { DIRTY } else { 0.0 };
        let shown = ui::fit_width(&name, room, Role::Label, None);
        let mut words =
            row![ui::t(&look, Role::Label, shown).wrapping(iced::widget::text::Wrapping::None)]
                .spacing(ui::tokens::SP2);
        if dirty {
            words = words.push(ui::tc(&look, Role::Label, Ink::Needs, "\u{2022}"));
        }
        container(words).center_y(Length::Fill).into()
    })
    .into()
}

fn group<'a>(
    look: &Look,
    state: &FilesState,
    path: &str,
    right: bool,
    body: Element<'a, Msg>,
) -> Element<'a, Msg> {
    let dirty = state
        .editors
        .get(path)
        .is_some_and(crate::app::files::editor::EditorDocument::is_dirty);
    let mut head = row![
        ui::file_mark(look, path),
        group_name(*look, format!("\u{200E}{}", name_of(path)), dirty),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    if right {
        head = head
            .push(ui::icon_btn(
                look,
                ui::icons::LAYOUT,
                "Swap with the main editor",
                IconSize::Sm,
                false,
                Some(shell(ShellMsg::SideSwap)),
            ))
            .push(ui::icon_btn(
                look,
                ui::icons::CLOSE_SMALL,
                "Close the side editor",
                IconSize::Sm,
                false,
                Some(shell(ShellMsg::SideClose)),
            ));
    }
    column![
        container(head)
            .height(Length::Fixed(HEAD))
            .align_y(iced::alignment::Vertical::Center)
            .padding([0.0, ui::tokens::SP3])
            .clip(true),
        container(body).height(Length::Fill),
    ]
    .width(Length::FillPortion(1))
    .into()
}

/// The open question about replacing or about several tree entries, over the screen.
pub(super) fn with_questions<'a>(
    state: &'a FilesState,
    look: &Look,
    screen: Element<'a, Msg>,
) -> Element<'a, Msg> {
    if let (Some(step), Some(preview)) = (state.shell.replace, &state.scm.replace_preview) {
        let dialog = match step {
            ReplaceStep::Preview => replace_preview(state, look, preview),
            ReplaceStep::Confirm => replace_confirm(state, look, preview),
        };
        return ui::modal(look, screen, dialog, shell(ShellMsg::ReplaceCancel));
    }
    match &state.shell.question {
        Some(question) => ui::modal(
            look,
            screen,
            tree_question(look, question),
            shell(ShellMsg::Answer(false)),
        ),
        None => screen,
    }
}

fn places(preview: &ReplacePreview) -> usize {
    preview.files.iter().map(|file| file.matches).sum()
}

fn replace_preview(
    state: &FilesState,
    look: &Look,
    preview: &ReplacePreview,
) -> Element<'static, Msg> {
    let blocked = unsaved_targets(preview, &unsaved_paths(state));
    let problem = if preview.truncated {
        Some("There are more matches than can be listed here, so nothing can be applied. Narrow the search and preview again.".to_string())
    } else {
        (!blocked.is_empty()).then(|| {
            format!(
                "Save or close the unsaved edits in {} first, then preview again.",
                blocked.join(", ")
            )
        })
    };
    let mut list = column![].spacing(ui::tokens::SP1);
    let mut room = PREVIEW_LINES;
    for file in &preview.files {
        list = list.push(
            row![
                container(
                    ui::t(look, Role::Label, format!("\u{200E}{}", file.path))
                        .wrapping(iced::widget::text::Wrapping::None)
                )
                .width(Length::Fill)
                .clip(true),
                ui::tc(
                    look,
                    Role::Caption,
                    Ink::Text3,
                    plural(file.matches, "place")
                ),
            ]
            .spacing(ui::tokens::SP2)
            .padding(iced::Padding {
                top: ui::tokens::SP2,
                ..iced::Padding::ZERO
            }),
        );
        let lines = changed_lines(file, room);
        room = room.saturating_sub(lines.len());
        for (number, before, after) in lines {
            for (mark, text, ink) in [
                (number.to_string(), before, Ink::Danger),
                (String::new(), after, Ink::Accent),
            ] {
                list = list.push(
                    row![
                        container(ui::tc(look, Role::MonoSm, Ink::Text3, mark)).width(40),
                        container(
                            ui::tc(look, Role::MonoSm, ink, ui::dialog::shorten(&text, 160))
                                .wrapping(iced::widget::text::Wrapping::None)
                        )
                        .width(Length::Fill)
                        .clip(true),
                    ]
                    .spacing(ui::tokens::SP2),
                );
            }
        }
    }
    let mut body = column![
        ui::t(
            look,
            Role::DialogTitle,
            format!(
                "Replace {} with {}",
                ui::dialog::shorten(&state.search.query, 30),
                ui::dialog::shorten(&state.scm.replacement, 30)
            )
        ),
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text2,
            format!(
                "{} in {}. Found by text search.",
                plural(places(preview), "place"),
                plural(preview.files.len(), "file")
            )
        ),
    ]
    .spacing(ui::tokens::SP3);
    if let Some(problem) = &problem {
        body = body.push(ui::tc(look, Role::Secondary, Ink::Danger, problem.clone()));
    }
    body = body.push(container(ui::scroll(look, list.width(Length::Fill))).height(300.0));
    body = body.push(
        row![
            Space::new().width(Length::Fill),
            ui::btn(look, Kind::Default, "Cancel").on_press(shell(ShellMsg::ReplaceCancel)),
            ui::btn(look, Kind::Primary, "Apply…")
                .on_press_maybe(problem.is_none().then(|| shell(ShellMsg::ReplaceContinue))),
        ]
        .spacing(ui::tokens::SP2),
    );
    ui::dialog_card(look, 640.0, body)
}

fn listing(look: &Look, names: Vec<String>) -> Element<'static, Msg> {
    let more = names.len().saturating_sub(LISTED);
    let mut list = column![].spacing(2);
    for name in names.into_iter().take(LISTED) {
        list = list.push(
            ui::tc(
                look,
                Role::Mono,
                Ink::Text,
                format!("\u{200E}{}", ui::dialog::shorten(&name, 56)),
            )
            .wrapping(iced::widget::text::Wrapping::None),
        );
    }
    if more > 0 {
        list = list.push(ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            format!("and {more} more"),
        ));
    }
    container(list).width(Length::Fill).clip(true).into()
}

fn question(
    look: &Look,
    title: String,
    said: String,
    names: Vec<String>,
    (kind, label): (Kind, String),
    on_confirm: Msg,
    on_cancel: Msg,
) -> Element<'static, Msg> {
    ui::dialog_card(
        look,
        520.0,
        column![
            ui::t(look, Role::DialogTitle, title),
            ui::tc(look, Role::Body, Ink::Text2, said),
            listing(look, names),
            row![
                Space::new().width(Length::Fill),
                ui::btn(look, Kind::Default, "Cancel").on_press(on_cancel),
                ui::btn(look, kind, label).on_press(on_confirm),
            ]
            .spacing(ui::tokens::SP2),
        ]
        .spacing(ui::tokens::SP3),
    )
}

fn replace_confirm(
    state: &FilesState,
    look: &Look,
    preview: &ReplacePreview,
) -> Element<'static, Msg> {
    let count = places(preview);
    let files = plural(preview.files.len(), "file");
    question(
        look,
        format!(
            "Replace “{}” with “{}” in {files}?",
            ui::dialog::shorten(&state.search.query, 40),
            ui::dialog::shorten(&state.scm.replacement, 40)
        ),
        format!(
            "{} in {files} change on disk. Open tabs reload. The old text is kept in Local History.",
            plural(count, "place")
        ),
        preview
            .files
            .iter()
            .map(|file| format!("{}  {}", file.path, plural(file.matches, "place")))
            .collect(),
        (Kind::Danger, format!("Replace {} in {files}", plural(count, "match"))),
        shell(ShellMsg::ReplaceContinue),
        shell(ShellMsg::ReplaceCancel),
    )
}

fn tree_question(look: &Look, asked: &TreeQuestion) -> Element<'static, Msg> {
    match asked {
        TreeQuestion::Delete(items) => {
            let count = plural(items.len(), "item");
            question(
                look,
                format!("Delete {count}?"),
                crate::system_words::on(
                    "They are moved to the Recycle Bin.",
                    "They are moved to the Trash.",
                )
                .to_string(),
                items
                    .iter()
                    .map(|(path, kind)| match kind {
                        EntryKind::Folder => format!("{path}/  and everything in it"),
                        EntryKind::File => path.clone(),
                    })
                    .collect(),
                (Kind::Danger, format!("Delete {count}")),
                shell(ShellMsg::Answer(true)),
                shell(ShellMsg::Answer(false)),
            )
        }
        TreeQuestion::Move { from, into } => {
            let what = match from.as_slice() {
                [only] => format!("“{}”", ui::dialog::shorten(name_of(only), 30)),
                _ => plural(from.len(), "item"),
            };
            let place = if into.is_empty() {
                "the project folder".to_string()
            } else {
                format!("{into}/")
            };
            question(
                look,
                format!("Move {what}?"),
                format!("Into {place}. Nothing is overwritten."),
                from.clone(),
                (Kind::Primary, format!("Move {what}")),
                shell(ShellMsg::Answer(true)),
                shell(ShellMsg::Answer(false)),
            )
        }
    }
}
