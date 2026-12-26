//! The drawing dialog: its name, tools, sheet and actions.

use crate::app::drawing::{DrawingMsg, Open};
use crate::app::{App, Msg};
use crate::drawing::editor::{Ask, Editor, EditorMsg};
use crate::drawing::parts;
use crate::theme::Palette;
use crate::ui::tokens::{SP2, SP3, SP4};
use crate::ui::{self, Look, Role, Verb};
use crate::ui::{IconSize, Kind, Size};
use iced::widget::{column, container, row, stack, Space};
use iced::{Alignment, Element, Length};

const WIDEST: f32 = 1240.0;
const TALLEST: f32 = 700.0;
const NAME_WIDTH: f32 = 250.0;
const WORDS_WIDTH: f32 = 220.0;

fn send(message: DrawingMsg) -> Msg {
    Msg::Drawing(message)
}

fn edit(message: EditorMsg) -> Msg {
    Msg::Drawing(DrawingMsg::Edit(message))
}

fn shown_name(editor: &Editor) -> &str {
    match editor.name.trim() {
        "" => "Drawing",
        name => name,
    }
}

pub(super) fn dialog(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let open = app.drawing.open.as_ref()?;
    let look = Look::from(p);
    let width = (app.window.width - 96.0).clamp(560.0, WIDEST);
    let height = (app.window.height - 120.0).clamp(360.0, TALLEST);
    let body = column![
        head(&look, &open.editor),
        toolbar(&look, &open.editor),
        sheet(&look, &open.editor),
        foot(&look, app, open),
    ]
    .spacing(SP3)
    .height(Length::Fixed(height));
    let card = ui::dialog_card(&look, width, body);
    let layer = ui::dialog_layer(&look, card);
    // Always two layers: a question coming and going must not open the dialog again.
    let question: Element<'_, Msg> = match question(&look, &open.editor) {
        Some(question) => ui::dialog_layer(&look, question),
        None => Space::new().into(),
    };
    Some(stack![layer, question].into())
}

fn question<'a>(look: &Look, editor: &Editor) -> Option<Element<'a, Msg>> {
    let name = shown_name(editor);
    Some(match editor.ask? {
        Ask::Clear => ui::confirm(
            look,
            Verb::Clear,
            "drawing",
            name,
            "loses everything drawn. Undo brings it back until you close.",
            edit(EditorMsg::Clear),
            edit(EditorMsg::KeepIt),
        ),
        Ask::Discard => ui::confirm(
            look,
            Verb::Discard,
            "drawing",
            name,
            "has changes that are not saved.",
            send(DrawingMsg::Discard),
            edit(EditorMsg::KeepIt),
        ),
    })
}

fn head<'a>(look: &Look, editor: &Editor) -> Element<'a, Msg> {
    let name: Element<'a, Msg> = ui::field(look, "Give it a name", editor.name.clone())
        .on_input(|name| edit(EditorMsg::Name(name)))
        .width(Length::Fixed(NAME_WIDTH))
        .into();
    let history = &editor.history;
    let undo = history.can_undo().then(|| edit(EditorMsg::Undo));
    let redo = history.can_redo().then(|| edit(EditorMsg::Redo));
    row![
        ui::tc(look, Role::DialogTitle, ui::Ink::Text, "Drawing"),
        name,
        Space::new().width(Length::Fill),
        parts::step(look, false, undo),
        parts::step(look, true, redo),
        ui::icon_btn(
            look,
            ui::icons::CLOSE,
            "Close",
            IconSize::Md,
            false,
            Some(send(DrawingMsg::Cancel)),
        ),
    ]
    .spacing(SP3)
    .align_y(Alignment::Center)
    .into()
}

fn toolbar<'a>(look: &Look, editor: &Editor) -> Element<'a, Msg> {
    let gap = || Space::new().width(Length::Fixed(SP3));
    let mut bar = row![].spacing(2).align_y(Alignment::Center);
    for tool in parts::tools(look, editor.tool, edit) {
        bar = bar.push(tool);
    }
    bar = bar.push(gap());
    for ink in parts::inks(look, editor.ink, edit) {
        bar = bar.push(ink);
    }
    bar = bar.push(gap());
    for weight in parts::weights(look, editor.weight, edit) {
        bar = bar.push(weight);
    }
    let clear = (!editor.items().is_empty()).then(|| edit(EditorMsg::AskClear));
    bar.push(Space::new().width(Length::Fill))
        .push(
            ui::btn(look, Kind::Ghost, "Clear")
                .size(Size::Sm)
                .on_press_maybe(clear),
        )
        .into()
}

fn sheet<'a>(look: &Look, editor: &'a Editor) -> Element<'a, Msg> {
    let typed = editor.typing.as_ref().map(|typing| {
        ui::field(look, "Words", typing.text.clone())
            .on_input(|text| edit(EditorMsg::Typed(text)))
            .on_submit(edit(EditorMsg::WordsDone))
            .id(iced::widget::Id::new(crate::drawing::WORDS_ID))
            .width(Length::Fixed(WORDS_WIDTH))
            .into()
    });
    parts::stage(look, editor, typed, edit)
}

fn save_button<'a>(look: &Look, open: &Open) -> Element<'a, Msg> {
    let button = ui::btn(look, Kind::Ghost, "Save")
        .trailing(ui::icons::CHEVRON_DOWN)
        .on_press(send(DrawingMsg::SaveMenu(!open.save_menu)));
    let menu = open.save_menu.then(|| {
        let item = |label: &str, png: bool| {
            ui::menu::menu_item(
                look,
                ui::list::Lead::None,
                label,
                None,
                false,
                Some(send(DrawingMsg::SaveAs { png })),
            )
        };
        ui::menu::menu(
            look,
            180.0,
            vec![item("PNG picture", true), item("SVG picture", false)],
        )
    });
    ui::anchored(button, menu, send(DrawingMsg::SaveMenu(false)))
}

fn foot<'a>(look: &Look, app: &App, open: &Open) -> Element<'a, Msg> {
    let editor = &open.editor;
    let drawn = !editor.items().is_empty();
    let copy = drawn.then(|| send(DrawingMsg::Copy));
    let mut actions = row![ui::btn(look, Kind::Ghost, "Copy picture").on_press_maybe(copy)]
        .spacing(SP2)
        .align_y(Alignment::Center);
    if drawn {
        actions = actions.push(save_button(look, open));
    }
    if let Some((_, name)) = crate::app::drawing::target(app, open) {
        let label = format!("Send to {}", ui::shorten(&name, 20));
        let to = drawn.then(|| send(DrawingMsg::Send));
        actions = actions.push(ui::btn(look, Kind::Ghost, label).on_press_maybe(to));
    }
    let said = editor
        .said
        .clone()
        .unwrap_or_else(|| "Agents read the name and the words, not the strokes.".to_string());
    let done = match open.note {
        Some(_) if open.id.is_some() => "Done",
        _ => "Add to note",
    };
    let finish = (!open.busy).then(|| send(DrawingMsg::Done));
    actions
        .push(
            container(ui::tc(look, Role::Secondary, ui::Ink::Text2, said))
                .padding([0.0, SP4])
                .width(Length::Fill),
        )
        .push(ui::btn(look, Kind::Ghost, "Cancel").on_press(send(DrawingMsg::Cancel)))
        .push(ui::btn(look, Kind::Primary, done).on_press_maybe(finish))
        .into()
}
