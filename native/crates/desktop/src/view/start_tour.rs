//! The guided tour's cover: the target cut out of a dim window, and the card beside it.

use crate::app::start_flow::StartMsg;
use crate::app::start_tour::{Tour, TourMsg, STEPS};
use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::look::alpha;
use crate::ui::spotlight::spotlight;
use crate::ui::start_kit::{dialog_shell, step_bar};
use crate::ui::tokens::{R_CARD, SP1, SP2, SP3, SP4};
use crate::ui::{self, Ink, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::{column, container, opaque, responsive, row, stack, Space};
use iced::{Element, Length, Padding, Rectangle};

const WIDTH: f32 = 380.0;
/// Room the card is given when it is placed, a little over its real height.
const HEIGHT: f32 = 200.0;
const GAP: f32 = 16.0;
const MARGIN: f32 = 12.0;
const AROUND: f32 = 6.0;

fn act(message: TourMsg) -> Msg {
    Msg::StartUi(StartMsg::Tour(message))
}

/// Where the card goes: right of the target, else left of it, else below or above.
fn place(target: Rectangle, width: f32, height: f32) -> (f32, f32) {
    let top = target.y.clamp(MARGIN, (height - HEIGHT).max(MARGIN));
    let right = target.x + target.width + GAP;
    if right + WIDTH <= width - MARGIN {
        return (right, top);
    }
    let left = target.x - GAP - WIDTH;
    if left >= MARGIN {
        return (left, top);
    }
    let x = target.x.clamp(MARGIN, (width - WIDTH - MARGIN).max(MARGIN));
    let below = target.y + target.height + GAP;
    if below + HEIGHT <= height - MARGIN {
        (x, below)
    } else {
        (x, (target.y - GAP - HEIGHT).max(MARGIN))
    }
}

fn card<'a>(look: &Look, tour: &Tour) -> Element<'a, Msg> {
    let (_, title, text) = STEPS[tour.step];
    let mut actions = row![
        ui::btn(look, ui::Kind::Ghost, "Skip tour")
            .size(Size::Sm)
            .on_press(act(TourMsg::Close)),
        Space::new().width(Length::Fill),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    if tour.previous().is_some() {
        actions = actions.push(
            ui::btn(look, ui::Kind::Default, "Back")
                .size(Size::Sm)
                .on_press(act(TourMsg::Back)),
        );
    }
    let next = if tour.next().is_some() {
        "Next"
    } else {
        "Done"
    };
    actions = actions.push(
        ui::btn(look, ui::Kind::Primary, next)
            .size(Size::Sm)
            .on_press(act(TourMsg::Next)),
    );
    let body = column![
        step_bar(look, tour.step, STEPS.len()),
        ui::line(
            look,
            Role::Secondary,
            Ink::Text3,
            format!("Step {} of {}", tour.step + 1, STEPS.len())
        ),
        ui::t(look, Role::DialogTitle, title),
        ui::tc(look, Role::Body, Ink::Text2, text),
        actions,
    ]
    .spacing(SP3);
    dialog_shell(look, container(body).padding(SP4 + SP1), WIDTH)
}

pub(super) fn layer(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let tour = app.start.tour.as_ref()?;
    let target = tour.target()?;
    let look = Look::new(p);
    let dim = alpha(p.bg, 72.0);
    let placed = responsive(move |size| {
        let (x, y) = place(target, size.width, size.height);
        container(card(&look, tour))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding {
                top: y,
                left: x,
                right: 0.0,
                bottom: 0.0,
            })
            .into()
    });
    let hole = spotlight(target.expand(AROUND), R_CARD, dim);
    Some(crate::ui::focus::layer(opaque(stack![hole, placed])))
}
