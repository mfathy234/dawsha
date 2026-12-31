//! The Chat view: the active agent's thread between its head line and the message box.

use super::chat_thread;
use crate::app::{App, Layout, Msg};
use crate::theme::Palette;
use crate::ui::{self, chat_rows, Kind, Look};
use dawsha_core::ids::SessionId;
use iced::widget::{column, container, responsive, row, Row, Space};
use iced::{Element, Length, Size};

const SHORT_PANE: f32 = 320.0;
/// The width of the background work beside the plan in a low pane.
const THIN_WORK: f32 = 136.0;
const ONE_LINE_PANE: f32 = 440.0;
const LARGE_WIDTH: f32 = 900.0;
const LARGE_HEIGHT: f32 = 560.0;

/// One pane's chat, in place of its terminal.
pub(super) fn pane_chat(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let (gap, edge) = if tight(app) {
        (ui::tokens::SP1, 0.0)
    } else {
        (ui::tokens::SP2, ui::tokens::SP2)
    };
    let low = low(app);
    let wide = width(app);
    // Everything over the box shares what the box leaves, so the box is always whole.
    let mut over = column![].spacing(gap).height(Length::Fill).clip(true);
    if let Some(error) = &app.chat.error {
        let error = ui::callout(&look, ui::Severity::Error, error.clone(), None);
        over = over.push(chat_rows::column_beside_bar(wide, error));
    }
    let plan = super::chat_dock::plan(app, &look, low);
    let strip = super::chat_strip::strip(app, &look, low && plan.is_some());
    let (plan, strip) = match (plan, strip) {
        (Some(plan), Some(strip)) if low => {
            let one = row![
                container(plan).width(Length::Fill),
                container(strip).width(Length::Fixed(THIN_WORK)),
            ]
            .spacing(ui::tokens::SP2);
            (None, Some(one.into()))
        }
        pair => pair,
    };
    if let Some(plan) = plan {
        over = over.push(chat_rows::column_beside_bar(wide, plan));
    }
    over = over.push(chat_thread::thread(app, &look));
    let cards = super::chat_dock::cards(app, &look);
    // A low pane scrolls its cards, so a question and its buttons can always be reached.
    let cards = if low {
        ui::scroll_fit(&look, cards, app.window.height)
    } else {
        cards
    };
    over = over.push(chat_rows::column_beside_bar(wide, cards));
    if let Some(strip) = strip {
        over = over.push(chat_rows::column_beside_bar(wide, strip));
    }
    let area = super::chat_box::area(app, &look);
    let body = column![over, chat_rows::column_beside_bar(wide, area)].spacing(gap);
    container(body)
        .padding(iced::Padding::ZERO.top(edge).bottom(ui::tokens::SP2))
        .height(Length::Fill)
        .into()
}

/// The width and height of the chat's pane.
pub(super) fn pane_size(app: &App) -> Option<(f32, f32)> {
    let session = app.chat.active_session()?;
    app.visible().into_iter().find_map(|(index, rect)| {
        let pane = app.panes.get(index)?;
        (pane.snapshot.session == session).then_some((rect.w, rect.h))
    })
}

/// The width of the chat's pane.
pub(super) fn width(app: &App) -> f32 {
    let pane = pane_size(app).map_or(app.window.width, |(width, _)| width);
    let side = app
        .chat
        .active_session()
        .and_then(|session| app.side_chats.beside(session, pane));
    pane - side.map_or(0.0, |side| side + crate::app::side_chat::GAP)
}

/// Whether the chat on screen is in a pane so low that everything round the thread is drawn tighter.
pub(super) fn tight(app: &App) -> bool {
    pane_size(app).is_some_and(|(width, height)| short_pane(width, height))
}

/// A stacked pane so low that a two line box would leave no thread, and wide enough for one line.
pub(super) fn short_pane(width: f32, height: f32) -> bool {
    height < SHORT_PANE && width >= ONE_LINE_PANE
}

/// Whether the chat on screen is in a pane too low for the plan and background work to have a row each.
pub(super) fn low(app: &App) -> bool {
    pane_size(app).is_some_and(|(_, height)| height < SHORT_PANE)
}

/// The bottom right pane, when it shows a chat that reaches under Pip's corner.
fn under_pip(app: &App) -> Option<(SessionId, crate::layout::Rect)> {
    let (index, rect) = app.visible().into_iter().max_by(|(_, a), (_, b)| {
        (a.y + a.h)
            .total_cmp(&(b.y + b.h))
            .then((a.x + a.w).total_cmp(&(b.x + b.w)))
    })?;
    let session = app.panes.get(index)?.snapshot.session;
    let beside = (rect.w - chat_rows::column_width(rect.w)) / 2.0;
    let reaches = beside < super::companion::wide(app, app.settings.pip.size.pixels()) + 16.0;
    (reaches && app.chat.shown(session)).then_some((session, rect))
}

/// The height of the message box under Pip's corner.
pub(crate) fn under_corner(app: &App) -> f32 {
    match under_pip(app) {
        Some((_, rect)) if short_pane(rect.w, rect.h) => 64.0,
        Some(_) => 96.0,
        None => 0.0,
    }
}

/// Whether a card or a row of the chat stands where Pip would, so Pip is not drawn.
pub(crate) fn hides_pip(app: &App) -> bool {
    // In its seat Pip stands on the pane's foot, under anything the chat shows.
    let corner = matches!(app.layout, Layout::Grid | Layout::Focus)
        && app.settings.pip.spot.is_none()
        && crate::app::pip_seat::seat(app).is_none();
    let Some((session, rect)) = under_pip(app).filter(|_| corner) else {
        return false;
    };
    let Some(chat) = app.chat.of(session) else {
        return false;
    };
    let compose = &chat.compose;
    let screen = &compose.screen;
    let card = screen.permission.is_some()
        || screen.ask.is_some()
        || screen.approval
        || screen.menu
        || screen.limit.is_some()
        || compose.pending.iter().any(|item| item.session == session);
    let rows = !compose.plan.is_empty() || !compose.background.is_empty();
    card || (rect.h < SHORT_PANE && rows)
}

/// The large picture over the whole window, while one is open.
pub(super) fn lightbox(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    if !app.chat_shown() {
        return None;
    }
    let lightbox = app.chat.lightbox?;
    let handle =
        app.chat
            .image_handle(lightbox.session, lightbox.turn_index, lightbox.image_index)?;
    let image_count = app
        .chat
        .stretches
        .iter()
        .find(|stretch| stretch.session == lightbox.session)
        .and_then(|stretch| stretch.turns.get(lightbox.turn_index))
        .map_or(0, |turn| turn.image_data.len());
    let look = Look::new(p);
    Some(
        responsive(move |size| {
            ui::modal(
                &look,
                Space::new().width(Length::Fill).height(Length::Fill),
                large_picture(&look, lightbox, handle.clone(), image_count, size),
                Msg::ChatLightboxClose,
            )
        })
        .into(),
    )
}

fn large_picture<'a>(
    look: &Look,
    lightbox: crate::chat::ChatLightbox,
    handle: iced::widget::image::Handle,
    image_count: usize,
    window: Size,
) -> Element<'a, Msg> {
    let action = |label: &'static str, action| {
        ui::btn(look, Kind::Ghost, label).on_press(Msg::ChatImageAction(
            lightbox.session,
            lightbox.turn_index,
            lightbox.image_index,
            action,
        ))
    };
    let mut actions = Row::new().spacing(ui::tokens::SP2);
    if image_count > 1 {
        actions = actions
            .push(ui::btn(look, Kind::Ghost, "Previous").on_press(Msg::ChatLightboxStep(-1)))
            .push(ui::btn(look, Kind::Ghost, "Next").on_press(Msg::ChatLightboxStep(1)));
    }
    actions = actions
        .push(action("Copy image", crate::chat::ChatImageAction::Copy))
        .push(action(
            "Open externally",
            crate::chat::ChatImageAction::Open,
        ))
        .push(action(
            "Reveal in folder",
            crate::chat::ChatImageAction::Reveal,
        ))
        .push(ui::btn(look, Kind::Primary, "Close").on_press(Msg::ChatLightboxClose));
    let width = (window.width - ui::tokens::SP8 * 2.0).min(LARGE_WIDTH);
    let height = (window.height - ui::tokens::SP8 * 4.0).min(LARGE_HEIGHT);
    ui::dialog_card(
        look,
        width,
        column![ui::image_full_handle(handle, height), actions.wrap()].spacing(ui::tokens::SP3),
    )
}
