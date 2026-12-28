//! Drawing on a picture: the tools, the picture with its marks, and the numbered comments.

use crate::app::turns::{MarkupMsg, TurnMsg};
use crate::app::{App, Msg};
use crate::drawing::canvas::Sheet;
use crate::drawing::editor::{EditorMsg, Tool};
use crate::drawing::model::{Ink as Pen, Pt, WORDS_SIZE};
use crate::drawing::parts;
use crate::drawing::svg::Colors;
use crate::markup::{Drawing, MarkupView, Which};
use crate::tried::Tried;
use crate::ui::markup::Pins;
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role, SegStyle};
use iced::widget::{canvas, column, container, image, row, stack, Column, Row, Space};
use iced::{Alignment, ContentFit, Element, Length, Padding, Size};

const WIDE: f32 = 1180.0;
/// Narrower than this, the comments go under the picture.
const BESIDE: f32 = 720.0;
const LIST_WIDE: f32 = 280.0;
const LIST_TALL: f32 = 112.0;
/// The dialog without its picture.
const AROUND: f32 = 220.0;
const PICTURE_LEAST: f32 = 180.0;
const WORDS_WIDTH: f32 = 220.0;

fn send(message: MarkupMsg) -> Msg {
    Msg::Turn(TurnMsg::Markup(message))
}

fn pin(at: Pt) -> Msg {
    send(MarkupMsg::Pin(at))
}

fn edit(message: EditorMsg) -> Msg {
    send(MarkupMsg::Edit(message))
}

/// The drawing dialog, and over it the question about unsent marks.
pub(in crate::view) fn layers<'a>(app: &'a App, look: &Look) -> Vec<Element<'a, Msg>> {
    let Some((view, drawing)) = app.turns.tries.marking.open() else {
        return Vec::new();
    };
    let Some(tried) = app.turns.tries.get(view.session, &view.title) else {
        return Vec::new();
    };
    let mut layers = vec![dialog(app, look, view, drawing, tried)];
    if view.asking {
        layers.push(question(look, &view.title));
    }
    layers
}

fn dialog<'a>(
    app: &'a App,
    look: &Look,
    view: &MarkupView,
    drawing: &'a Drawing,
    tried: &Tried,
) -> Element<'a, Msg> {
    let width = WIDE.min(app.window.width - 2.0 * ui::tokens::SP4);
    let inner = width - 2.0 * ui::tokens::SP6;
    let beside = inner >= BESIDE;
    let room = if beside {
        inner - LIST_WIDE - ui::tokens::SP4
    } else {
        inner
    };
    let under = if beside { 0.0 } else { LIST_TALL };
    let tall = (app.window.height - AROUND - under).max(PICTURE_LEAST);
    let picture = stage(look, drawing, room, tall);
    let middle: Element<'a, Msg> = if beside {
        row![
            container(picture).center_x(Length::Fixed(room)),
            list(look, drawing, tall)
        ]
        .spacing(ui::tokens::SP4)
        .into()
    } else {
        column![
            container(picture).center_x(Length::Fill),
            list(look, drawing, LIST_TALL)
        ]
        .spacing(ui::tokens::SP3)
        .into()
    };
    let older = app
        .turns
        .tries
        .older_marks(view.session, tried)
        .filter(|which| *which == view.which)
        .map(|which| ui::tc(look, Role::Secondary, Ink::Needs, older_words(which)));
    let mut body = column![head(look, view, tried)].spacing(ui::tokens::SP3);
    if let Some(older) = older {
        body = body.push(older);
    }
    let body = body
        .push(tools(look, drawing))
        .push(middle)
        .push(foot(look, drawing));
    let most = app.window.height - 2.0 * (ui::tokens::SP4 + ui::tokens::SP6);
    ui::dialog_layer_closing(
        look,
        ui::dialog_card(look, width, ui::scroll_fit(look, body, most)),
        send(MarkupMsg::Close),
    )
}

pub(super) fn older_words(which: Which) -> &'static str {
    match which {
        Which::Built => "The agent made a newer picture.",
        Which::Mockup => "The mockup was changed.",
    }
}

fn head<'a>(look: &Look, view: &MarkupView, tried: &Tried) -> Element<'a, Msg> {
    let title = format!("Draw on “{}”", ui::fit_text(&view.title, 60));
    let mut head = row![ui::tc(look, Role::DialogTitle, Ink::Text, title).width(Length::Fill)]
        .spacing(ui::tokens::SP3)
        .align_y(Alignment::Center);
    if tried.mockup.is_some() {
        let built = view.which == Which::Built;
        head = head.push(ui::segmented(
            look,
            SegStyle::Soft,
            false,
            vec![
                ui::segment("Built", built, send(MarkupMsg::Show(Which::Built))),
                ui::segment("Mockup", !built, send(MarkupMsg::Show(Which::Mockup))),
            ],
        ));
    }
    let close = Some(send(MarkupMsg::Close));
    head.push(ui::icon_btn(
        look,
        icons::CLOSE,
        "Close",
        IconSize::Sm,
        false,
        close,
    ))
    .into()
}

fn tools<'a>(look: &Look, drawing: &Drawing) -> Element<'a, Msg> {
    let editor = &drawing.editor;
    let gap = || Space::new().width(Length::Fixed(ui::tokens::SP3));
    let current = (!drawing.commenting).then_some(editor.tool);
    let shown = [Tool::Pen, Tool::Arrow, Tool::Box, Tool::Words, Tool::Eraser];
    let mut bar = Row::with_children(parts::tools_of(look, &shown, current, edit))
        .spacing(2)
        .align_y(Alignment::Center);
    bar = bar.push(parts::comment(
        look,
        drawing.commenting,
        send(MarkupMsg::CommentTool),
    ));
    bar = bar.push(gap());
    let inks = [Pen::Red, Pen::Ink, Pen::Blue, Pen::Amber];
    for ink in parts::inks_of(look, &inks, editor.ink, edit) {
        bar = bar.push(ink);
    }
    let undo = editor.history.can_undo().then(|| edit(EditorMsg::Undo));
    let redo = editor.history.can_redo().then(|| edit(EditorMsg::Redo));
    bar.push(gap())
        .push(parts::step(look, false, undo))
        .push(parts::step(look, true, redo))
        .wrap()
        .into()
}

fn fitted(frame: Size, width: f32, tall: f32) -> Size {
    let scale = (width / frame.width).min(tall / frame.height);
    Size::new(frame.width * scale, frame.height * scale)
}

fn stage<'a>(look: &Look, drawing: &'a Drawing, room: f32, tall: f32) -> Element<'a, Msg> {
    let Some(frame) = drawing.editor.frame else {
        return Space::new().into();
    };
    let size = fitted(frame, room, tall);
    let (width, height) = (Length::Fixed(size.width), Length::Fixed(size.height));
    let under = image(drawing.picture.clone())
        .width(width)
        .height(height)
        .content_fit(ContentFit::Fill);
    let sheet = canvas(Sheet {
        editor: &drawing.editor,
        colors: Colors::of(&look.p),
        marked: look.p.raised,
        send: Box::new(edit),
    })
    .width(width)
    .height(height);
    let at = drawing.pins.iter().map(|pin| pin.at).collect();
    let on_pin = drawing.commenting.then_some(pin as fn(Pt) -> Msg);
    let pins = canvas(Pins::new(look, at, on_pin))
        .width(width)
        .height(height);
    let mut layers = stack![under, sheet, pins].width(width).height(height);
    if let Some(typing) = &drawing.editor.typing {
        let field = ui::field(look, "Words", typing.text.clone())
            .on_input(|text| edit(EditorMsg::Typed(text)))
            .on_submit(edit(EditorMsg::WordsDone))
            .id(iced::widget::Id::new(crate::drawing::WORDS_ID))
            .width(Length::Fixed(WORDS_WIDTH));
        let place = Padding::ZERO
            .left(typing.screen.x.min((size.width - WORDS_WIDTH).max(0.0)))
            .top((typing.screen.y - WORDS_SIZE * typing.scale).max(0.0));
        layers = layers.push(container(field).padding(place));
    }
    layers.into()
}

fn list<'a>(look: &Look, drawing: &Drawing, tall: f32) -> Element<'a, Msg> {
    let mut list = Column::new().spacing(ui::tokens::SP2);
    if drawing.pins.is_empty() {
        let hint = "To write a comment, pick the comment tool and press on the picture.";
        list = list.push(ui::tc(look, Role::Secondary, Ink::Text3, hint));
    }
    for at in 0..drawing.pins.len() {
        list = list.push(comment(look, drawing, at));
    }
    container(ui::scroll_fit(look, list, tall))
        .width(Length::Fill)
        .into()
}

fn comment<'a>(look: &Look, drawing: &Drawing, at: usize) -> Element<'a, Msg> {
    let number = at + 1;
    let words: Element<'a, Msg> = match &drawing.field {
        Some((open, words)) if *open == at => ui::field(look, "What is wrong here", words.clone())
            .on_input(|words| send(MarkupMsg::PinText(words)))
            .on_submit(send(MarkupMsg::PinDone))
            .id(iced::widget::Id::new(crate::markup::FIELD_ID))
            .into(),
        _ => {
            let text = drawing.pins.get(at).map_or("", |pin| pin.text.as_str());
            let text = if text.is_empty() {
                "No words yet"
            } else {
                text
            };
            ui::tc(look, Role::Body, Ink::Text, text.to_owned())
                .width(Length::Fill)
                .into()
        }
    };
    let press_btn = |icon, tip, message| {
        ui::icon_btn(look, icon, tip, IconSize::Sm, false, Some(send(message)))
    };
    row![
        ui::line(look, Role::CardTitle, Ink::Text, format!("{number}.")),
        words,
        press_btn(icons::TOOL_EDIT, "Edit", MarkupMsg::PinEdit(at)),
        press_btn(icons::TRASH, "Remove", MarkupMsg::PinRemove(at)),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center)
    .into()
}

fn foot<'a>(look: &Look, drawing: &Drawing) -> Element<'a, Msg> {
    let ready = drawing.marked() && !drawing.busy;
    let back = ui::btn(look, Kind::Primary, "Send back")
        .on_press_maybe(ready.then(|| send(MarkupMsg::Send)));
    let usual = "The agent gets a copy with your marks. The picture itself is not changed.";
    let said = drawing.editor.said.clone().unwrap_or_else(|| usual.into());
    row![
        back,
        ui::tc(look, Role::Secondary, Ink::Text3, said).width(Length::Fill)
    ]
    .spacing(ui::tokens::SP3)
    .align_y(Alignment::Center)
    .into()
}

fn question<'a>(look: &Look, title: &str) -> Element<'a, Msg> {
    let name = ui::shorten(title, 28);
    let body = ui::tc(
        look,
        Role::Body,
        Ink::Text2,
        format!("The marks on “{name}” were not sent."),
    );
    let discard = ui::btn(look, Kind::Danger, format!("Discard marks on “{name}”"))
        .on_press(send(MarkupMsg::Discard));
    let keep = ui::btn(look, Kind::Primary, "Keep marks").on_press(send(MarkupMsg::Keep));
    let actions = vec![discard.into(), keep.into()];
    ui::dialog_layer(
        look,
        ui::dialog_frame(look, "Keep your marks?", body.into(), actions),
    )
}
