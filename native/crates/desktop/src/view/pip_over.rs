//! What opens from Pip itself: the right-click menu, the layer that holds a drag and the introduction.

use crate::app::{App, Msg, PipMsg};
use crate::mini::Pill;
use crate::theme::Palette;
use crate::ui::{self, tokens::*, Ink, Kind, Look, Role};
use iced::widget::{column, container, mouse_area, row, Space};
use iced::{Element, Length, Padding};

const MENU_WIDTH: f32 = 230.0;
const MENU_HEIGHT: f32 = 370.0;
const MENU_ROW: f32 = 34.0;
const INTRO_WIDTH: f32 = 270.0;
/// Two lines and the buttons.
const INTRO_HEIGHT: f32 = 104.0;

fn send(message: PipMsg) -> Msg {
    Msg::Pip(message)
}

/// Pip's first words, one step at a time.
pub(super) fn intro_card(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    let step = intro_step(app)?;
    Some(intro(app, &Look::new(p), step))
}

fn intro_step(app: &App) -> Option<usize> {
    app.pip_ui
        .intro
        .filter(|_| !app.dialog_open() && !app.show_new)
}

pub(super) fn intro_room(app: &App) -> Option<iced::Rectangle> {
    intro_step(app).map(|_| card_room(app, INTRO_WIDTH, INTRO_HEIGHT))
}

pub(super) fn layers(app: &App, p: Palette) -> Vec<Element<'static, Msg>> {
    let mut layers = Vec::new();
    let look = Look::new(p);
    if app.pip_ui.drag.get().is_some() {
        layers.push(
            mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
                .on_release(send(PipMsg::Release))
                .on_exit(send(PipMsg::Release))
                .interaction(iced::mouse::Interaction::Idle)
                .into(),
        );
    }
    if let Some((at, _)) = app.pip_ui.menu {
        layers.push(menu(app, &look, at));
    }
    layers
}

fn menu(app: &App, look: &Look, at: iced::Point) -> Element<'static, Msg> {
    let needs = crate::mini::rows(&app.panes)
        .into_iter()
        .filter(|row| row.pill == Pill::NeedsYou)
        .count();
    let item = |label: &str, hint: Option<String>, message: Option<PipMsg>| {
        ui::menu_item(
            look,
            ui::Lead::None,
            label.to_string(),
            hint,
            false,
            message.map(send),
        )
    };
    let who = app.settings.pip.who;
    let mut items = vec![
        item(
            "Go to what needs me",
            (needs > 0).then(|| needs.to_string()),
            (needs > 0).then_some(PipMsg::ShowNeeds),
        ),
        item(
            "Start a session",
            Some("Ctrl N".to_string()),
            Some(PipMsg::Start),
        ),
        item("Recap my day", None, Some(PipMsg::Recap)),
        item(
            if app.settings.pip.focus_until > 0 {
                "Stop the focus timer"
            } else {
                "Focus timer 25 min"
            },
            None,
            Some(PipMsg::Focus),
        ),
        ui::menu_separator(look),
    ];
    let moves = crate::app::pip_may_move(app);
    let treats = who.treats();
    // With nothing allowed to move there is no toy to offer.
    if treats.is_empty() || !moves {
        items.push(item(who.pet_label(), None, Some(PipMsg::Pet)));
        if moves {
            items.push(item(who.play_label(), None, Some(PipMsg::Play)));
        }
    } else {
        items.extend(
            treats
                .iter()
                .map(|&(label, treat)| item(label, None, Some(PipMsg::Give(treat)))),
        );
    }
    let together = app.settings.pip.with.filter(|_| moves);
    if together.is_some() {
        let words = app.settings.pip.bond.menu_label();
        items.push(item(words, None, Some(PipMsg::Together)));
    }
    items.extend([
        item(
            if app.pip_ui.napping {
                who.wake_label()
            } else {
                "Nap until something happens"
            },
            None,
            Some(PipMsg::Nap),
        ),
        ui::menu_separator(look),
        item(who.customize_entry(), None, Some(PipMsg::Customize)),
        item(who.switch_label(), None, Some(PipMsg::Switch)),
        item(who.hide_label(), None, Some(PipMsg::Hide)),
    ]);
    // A pat and a toy are in the height already.
    let more = treats.len().saturating_sub(2) + usize::from(together.is_some());
    let height = MENU_HEIGHT + more as f32 * MENU_ROW;
    let x = at.x.min(app.window.width - MENU_WIDTH - SP2).max(SP2);
    let y = at.y.min(app.window.height - height).max(SP2);
    ui::popup_layer(
        ui::menu(look, MENU_WIDTH, items),
        ui::Anchor::At(x, y),
        send(PipMsg::CloseMenu),
    )
}

/// Where a card over Pip goes: its distance from the right edge, and from the top or the bottom edge.
enum Spot {
    Under(f32, f32),
    Above(f32, f32),
}

fn spot(app: &App, width: f32) -> Spot {
    let size = app.settings.pip.size.pixels();
    let (left, mut top) = crate::app::pip_place(app, std::time::Instant::now());
    let mut height = size;
    if app.settings.pip.focus_until > 0 {
        top -= super::FOCUS_CHIP.1;
        height += super::FOCUS_CHIP.1;
    }
    let right = (app.window.width - (left + size))
        .min(app.window.width - width - 8.0)
        .max(8.0);
    // Near the top of the window the card goes under Pip instead.
    if top < app.window.height / 2.0 {
        Spot::Under(right, top + height + SP2)
    } else {
        Spot::Above(right, (app.window.height - top + SP2).max(8.0))
    }
}

/// The room a card of about this size takes, with a little air around it.
pub(super) fn card_room(app: &App, width: f32, height: f32) -> iced::Rectangle {
    let (right, top) = match spot(app, width) {
        Spot::Under(right, top) => (right, top),
        Spot::Above(right, bottom) => (right, app.window.height - bottom - height),
    };
    iced::Rectangle {
        x: app.window.width - right - width - SP2,
        y: top - SP2,
        width: width + 2.0 * SP2,
        height: height + 2.0 * SP2,
    }
}

/// A card over Pip, kept inside the window.
pub(super) fn over_pip<'a>(app: &App, card: Element<'a, Msg>, width: f32) -> Element<'a, Msg> {
    let placed = container(card).width(Length::Fill).height(Length::Fill);
    match spot(app, width) {
        Spot::Under(right, top) => placed
            .padding(Padding {
                right,
                top,
                ..Padding::ZERO
            })
            .align_right(Length::Fill)
            .into(),
        Spot::Above(right, bottom) => placed
            .padding(Padding {
                right,
                bottom,
                ..Padding::ZERO
            })
            .align_right(Length::Fill)
            .align_bottom(Length::Fill)
            .into(),
    }
}

fn intro(app: &App, look: &Look, step: usize) -> Element<'static, Msg> {
    let words = app.settings.pip.who.intro();
    let last = step + 1 >= words.len();
    let mut buttons = row![
        ui::line(
            look,
            Role::Caption,
            Ink::Text3,
            format!("{} of {}", step + 1, words.len())
        ),
        Space::new().width(Length::Fill),
    ]
    .spacing(SP2)
    .align_y(iced::Alignment::Center);
    if !last {
        buttons = buttons.push(
            ui::btn(look, Kind::Ghost, "Skip")
                .size(ui::Size::Sm)
                .on_press(send(PipMsg::IntroSkip)),
        );
    }
    buttons = buttons.push(
        ui::btn(look, Kind::Primary, if last { "Got it" } else { "Next" })
            .size(ui::Size::Sm)
            .on_press(send(PipMsg::IntroNext)),
    );
    let body = column![
        ui::tc(
            look,
            Role::Body,
            Ink::Text,
            words.get(step).copied().unwrap_or_default()
        ),
        buttons
    ]
    .spacing(SP2);
    let card = ui::menu(
        look,
        INTRO_WIDTH,
        vec![container(body).padding(Padding::from([SP2, SP3])).into()],
    );
    over_pip(app, card, INTRO_WIDTH)
}
