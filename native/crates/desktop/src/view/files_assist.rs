//! The completion list, the signature above the caret and the quick fixes.

use crate::app::files::assist::AssistMsg;
use crate::app::files::editor::EditorDocument;
use crate::app::files::editor_actions::EditorMsg;
use crate::app::Msg;
use crate::files_ui::{FilesMsg, FilesState};
use crate::ui::{self, Ink, Look, Role};
use iced::widget::{column, container, rich_text, span};
use iced::{Element, Length, Padding};

const WIDTH: f32 = 420.0;
const ROW: f32 = 28.0;
const ROWS: usize = 8;

fn msg(message: AssistMsg) -> Msg {
    Msg::Files(FilesMsg::Editor(EditorMsg::Assist(message)))
}

/// A panel placed beside a point of the editor: under its line when there is room, else over it.
fn place<'a>(
    content: Element<'a, Msg>,
    at: crate::ui::code_editor::CaretAt,
    height: f32,
    above: bool,
) -> Element<'a, Msg> {
    let under = at.top + at.line;
    let over = at.top - height;
    let top = if above && over >= 0.0 {
        over
    } else if under + height <= at.editor.height || over < 0.0 {
        under
    } else {
        over
    };
    let left = at.x.min(at.editor.width - WIDTH - 8.0).max(0.0);
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: top.max(0.0),
            left,
            ..Padding::ZERO
        })
        .into()
}

fn line<'a>(
    look: &Look,
    label: String,
    hint: String,
    selected: bool,
    on_press: Msg,
) -> Element<'a, Msg> {
    ui::list_row(look, label)
        .plain(Ink::Text)
        .meta(hint)
        .compact()
        .selected(selected)
        .on_press(on_press)
        .into()
}

/// The rows around the selected one.
fn window(count: usize, selected: usize) -> std::ops::Range<usize> {
    let first = selected.saturating_sub(ROWS - 1);
    first..(first + ROWS).min(count)
}

/// Where a signature too long for one line continues: after a comma or a bracket, else at a space.
fn signature_breaks(label: &str, columns: usize) -> Vec<usize> {
    let mut breaks = Vec::new();
    let (mut start, mut width) = (0, 0);
    let (mut mark, mut space) = (None, None);
    for (at, ch) in label.char_indices() {
        width += 1;
        if width > columns {
            if let Some(cut) = mark.or(space).filter(|&cut| cut > start) {
                breaks.push(cut);
                start = cut;
                width = label[cut..=at].chars().count();
                (mark, space) = (None, None);
            }
        }
        match ch {
            // Not between a bracket and its own closer, so `()` stays together.
            ',' | '(' | '[' | '{' | '<' if !label[at + 1..].starts_with([')', ']', '}', '>']) => {
                mark = Some(at + 1);
            }
            ' ' => space = Some(at + 1),
            _ => {}
        }
    }
    breaks
}

/// The signature with the current parameter in the accent, broken where `breaks` says.
fn label<'a>(
    look: &Look,
    text: &str,
    current: std::ops::Range<usize>,
    breaks: &[usize],
) -> Element<'a, Msg> {
    let mut edges = vec![0, current.start, current.end, text.len()];
    edges.extend_from_slice(breaks);
    edges.sort_unstable();
    edges.dedup();
    let spans: Vec<iced::widget::text::Span<'a, (), iced::Font>> = edges
        .windows(2)
        .map(|edge| {
            let (from, to) = (edge[0], edge[1]);
            let lead = if breaks.contains(&from) { "\n" } else { "" };
            let ink = if current.contains(&from) {
                Ink::Accent
            } else {
                Ink::Text2
            };
            span(format!("{lead}{}", &text[from..to])).color(look.ink(ink))
        })
        .collect();
    let (size, line, font) = Role::Mono.metrics();
    rich_text(spans)
        .size(size)
        .font(font)
        .line_height(iced::widget::text::LineHeight::Absolute(line.into()))
        .into()
}

pub(super) fn layer<'a>(
    state: &'a FilesState,
    path: &str,
    document: &'a EditorDocument,
    look: &Look,
) -> Option<Element<'a, Msg>> {
    let assist = &state.editor_ui.assist;
    let buffer = document.editor.buffer();
    let caret = document.editor.selections().primary().head;
    let at = |offset: usize| document.view.caret_at(buffer, offset);
    let menu = |rows: Vec<Element<'a, Msg>>| ui::float(look, column(rows).width(WIDTH).into());
    if let Some(fixes) = assist
        .fixes
        .as_ref()
        .filter(|held| held.ticket.path == path)
    {
        let rows: Vec<_> = window(fixes.list.len(), fixes.selected)
            .map(|index| {
                line(
                    look,
                    fixes.list[index].title.clone(),
                    String::new(),
                    index == fixes.selected,
                    msg(AssistMsg::Choose(index)),
                )
            })
            .collect();
        let height = rows.len() as f32 * ROW + 8.0;
        return Some(place(menu(rows), at(caret)?, height, false));
    }
    if let Some(list) = assist
        .completion
        .as_ref()
        .filter(|held| held.ticket.path == path && held.ticket.caret == caret)
    {
        let rows: Vec<_> = window(list.shown.len(), list.selected)
            .map(|index| {
                let item = &list.items[list.shown[index]];
                let hint = if item.detail.is_empty() {
                    item.kind.to_string()
                } else {
                    item.detail.chars().take(40).collect()
                };
                line(
                    look,
                    item.label.clone(),
                    hint,
                    index == list.selected,
                    msg(AssistMsg::Pick(index)),
                )
            })
            .collect();
        let height = rows.len() as f32 * ROW + 8.0;
        return Some(place(menu(rows), at(list.start)?, height, false));
    }
    let (ticket, signature) = assist
        .signature
        .as_ref()
        .filter(|(ticket, _)| ticket.path == path)?;
    let (start, end) = signature
        .parameter
        .filter(|&(start, end)| signature.label.get(start..end).is_some())
        .unwrap_or((0, 0));
    let advance = ui::text_width("0", Role::Mono, None).max(1.0);
    let columns = ((WIDTH / advance) as usize).saturating_sub(1);
    let breaks = signature_breaks(&signature.label, columns);
    let mut body = column![label(look, &signature.label, start..end, &breaks)]
        .spacing(ui::tokens::SP1)
        .width(WIDTH);
    let mut height = 18.0 + 18.0 * (breaks.len() + 1) as f32;
    if !signature.documentation.is_empty() {
        height += 18.0 * signature.documentation.lines().count() as f32;
        body = body.push(ui::tc(
            look,
            Role::Caption,
            Ink::Text3,
            signature.documentation.clone(),
        ));
    }
    Some(place(
        ui::float(look, body.into()),
        at(ticket.caret.min(buffer.len_chars()))?,
        height,
        true,
    ))
}
