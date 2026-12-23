//! What opens from Pip itself: the right-click menu, the layer that holds a drag and the introduction.

use crate::app::{App, Msg, PipMsg, INTRO};
use crate::mini::Pill;
use crate::theme::Palette;
use crate::ui::{self, tokens::*, Ink, Kind, Look, Role};
use iced::widget::{column, container, mouse_area, row, Space};
use iced::{Element, Length, Padding};

const MENU_WIDTH: f32 = 230.0;
const MENU_HEIGHT: f32 = 300.0;
const INTRO_WIDTH: f32 = 270.0;

fn send(message: PipMsg) -> Msg {
    Msg::Pip(message)
}

pub(super) fn layers(app: &App, p: Palette) -> Vec<Element<'static, Msg>> {
    let mut layers = Vec::new();
    let look = Look::new(p);
    if let Some(step) = app
        .pip_ui
        .intro
        .filter(|_| !app.dialog_open() && !app.show_new)
    {
        layers.push(intro(app, &look, step));
    }
    if app.pip_ui.drag.is_some() {
        layers.push(
            mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
                .on_release(send(PipMsg::Release))
                .on_exit(send(PipMsg::Release))
                .interaction(iced::mouse::Interaction::Grabbing)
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
    let items = vec![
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
        item("Pet Pip", None, Some(PipMsg::Pet)),
        item(
            if app.pip_ui.napping {
                "Wake Pip up"
            } else {
                "Nap until something happens"
            },
            None,
            Some(PipMsg::Nap),
        ),
        item("Customize Pip…", None, Some(PipMsg::Customize)),
        item("Hide Pip", None, Some(PipMsg::Hide)),
    ];
    let x = at.x.min(app.window.width - MENU_WIDTH - SP2).max(SP2);
    let y = at.y.min(app.window.height - MENU_HEIGHT).max(SP2);
    ui::popup_layer(
        ui::menu(look, MENU_WIDTH, items),
        ui::Anchor::At(x, y),
        send(PipMsg::CloseMenu),
    )
}

/// A card over Pip, kept inside the window.
pub(super) fn over_pip<'a>(app: &App, card: Element<'a, Msg>, width: f32) -> Element<'a, Msg> {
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
    let placed = container(card).width(Length::Fill).height(Length::Fill);
    // Near the top of the window the card goes under Pip instead.
    if top < app.window.height / 2.0 {
        return placed
            .padding(Padding {
                right,
                top: top + height + SP2,
                ..Padding::ZERO
            })
            .align_right(Length::Fill)
            .into();
    }
    placed
        .padding(Padding {
            right,
            bottom: (app.window.height - top + SP2).max(8.0),
            ..Padding::ZERO
        })
        .align_right(Length::Fill)
        .align_bottom(Length::Fill)
        .into()
}

fn intro(app: &App, look: &Look, step: usize) -> Element<'static, Msg> {
    let last = step + 1 >= INTRO.len();
    let mut buttons = row![
        ui::line(
            look,
            Role::Caption,
            Ink::Text3,
            format!("{} of {}", step + 1, INTRO.len())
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
            INTRO.get(step).copied().unwrap_or_default()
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
