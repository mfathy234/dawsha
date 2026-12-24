//! The In this chat tab: what the focused session planned, used and started, one foldable card per kind.

mod connectors;
pub(super) mod extra;
mod files;
mod helpers;
mod lists;
mod ports;
mod tiles;
mod todo;
pub(super) use todo::finished as finished_steps;

use crate::app::{App, Msg};
use crate::panel::{ChatCard, InChatMsg, SessionState};
use crate::theme::Palette;
use crate::ui::{self, icons, Ink, Look, Role};
use iced::widget::{column, container, mouse_area, row, Column, Space};
use iced::{Alignment, Element, Length, Padding};

/// The body of the In this chat tab, `width` wide with its padding.
pub(in crate::view) fn in_chat_body(app: &App, p: Palette, width: f32) -> Element<'_, Msg> {
    let look = Look::new(p);
    let state = &app.panel.session;
    let mut body = Column::new().spacing(ui::tokens::SP2);
    if let Some(text) = note(app) {
        body = body.push(boxed_note(&look, text));
    }
    if let Some(hint) = stuck(app) {
        body = body.push(ui::empty_line(&look, hint));
    }
    for error in [&state.inventory_error, &state.workers_error]
        .into_iter()
        .flatten()
    {
        body = body.push(ui::tc(&look, Role::Secondary, Ink::Danger, error.clone()));
    }
    if !supported(app) {
        return body.into();
    }
    if state.inventory.truncated {
        body = body.push(boxed_note(
            &look,
            "Still reading this long log. The lists fill in as it goes.".to_string(),
        ));
    }
    let helpers = helpers::helpers(state);
    let across = match width - 2.0 * ui::tokens::SP3 {
        room if room >= FOUR_ACROSS => 4,
        room if room >= THREE_ACROSS => 3,
        _ => 2,
    };
    body = body.push(tiles::tiles(app, &look, helpers.running, across));
    let narrow = width - 2.0 * ui::tokens::SP3 < THREE_ACROSS;
    body = body.push(cards(app, &look, helpers, narrow));
    body = body.push(
        ui::btn(&look, ui::Kind::Default, "Continue in a new session")
            .size(ui::Size::Sm)
            .fill()
            .on_press(Msg::InChat(InChatMsg::Continue)),
    );
    let dragging = state.ui.drag.is_some();
    let body = ui::on_release_anywhere(body, dragging.then_some(Msg::InChat(InChatMsg::Drop)));
    ui::on_escape_maybe(body, dragging.then_some(Msg::InChat(InChatMsg::DragCancel)))
}

/// The cards in the order the person keeps them.
fn cards<'a>(
    app: &'a App,
    look: &Look,
    helpers: helpers::Helpers,
    narrow: bool,
) -> Column<'a, Msg> {
    let state = &app.panel.session;
    let folder = folder(app);
    let order = &app.settings.sessions.chat_order;
    let drag = state.ui.drag;
    let place = |wanted: ChatCard| order.iter().position(|each| *each == wanted);
    let mut helpers = Some(helpers);
    let mut cards = Column::new();
    for kind in order {
        let next = match kind {
            ChatCard::Todo => Some(todo::todo_card(app, look)),
            ChatCard::Connectors => Some(connectors::connectors_card(look, state, narrow)),
            ChatCard::Files => Some(files::files_card(look, state, folder)),
            ChatCard::Commands => Some(extra::commands_card(look, state)),
            ChatCard::Skills => Some(lists::skills_card(look, state, folder)),
            ChatCard::Artifacts => Some(lists::artifacts_card(look, state, folder)),
            ChatCard::Pulls => Some(lists::pulls_card(look, state)),
            ChatCard::Helpers => helpers
                .take()
                .map(|found| helpers::helpers_card(look, state, found)),
            ChatCard::Ports => Some(ports::ports_card(app, look)),
        };
        if let Some(next) = next {
            // The line shows the side of the card the dragged one will stand on.
            let target = drag.filter(|(from, over)| over == kind && from != over);
            let below = target.is_some_and(|(from, over)| place(from) < place(over));
            let slot = |marked: bool| -> Element<'_, Msg> { ui::card::drop_slot(look, marked) };
            let card = column![
                slot(target.is_some() && !below),
                container(next).id(iced::widget::Id::new(kind.id())),
                slot(target.is_some() && below),
            ]
            .spacing(2);
            cards = cards.push(mouse_area(card).on_enter(Msg::InChat(InChatMsg::DragOver(*kind))));
        }
    }
    cards
}

fn folder(app: &App) -> &str {
    app.panes
        .get(app.focused)
        .and_then(|pane| pane.launch.as_ref())
        .map_or("", |launch| launch.cwd.as_str())
}

/// The path inside the project folder, with forward slashes, or nothing when it is outside.
fn inside(root: &str, path: &str) -> Option<String> {
    path.get(..root.len())
        .filter(|head| !root.is_empty() && head.eq_ignore_ascii_case(root))
        .and_then(|_| path[root.len()..].strip_prefix(['\\', '/']))
        .map(|path| path.replace('\\', "/"))
}

/// Antigravity shows its cards only once its log gives something.
fn supported(app: &App) -> bool {
    app.panes
        .get(app.focused)
        .is_some_and(|pane| pane.kind.agent().is_some())
}

/// Why the cards are empty, when there is a reason to give.
fn note(app: &App) -> Option<String> {
    let state = &app.panel.session;
    let pane = app.panes.get(app.focused)?;
    let text = match pane.kind {
        crate::pane::Kind::Shell => "Not available for a shell yet.".to_string(),
        _ if pane.agent_session.is_none() => {
            "Waiting for the session to start. It fills in after your first message.".to_string()
        }
        _ if state.inventory_loaded_at.is_none() => "Reading the session log…".to_string(),
        _ if !state.inventory.log_found => {
            "No session log yet. It appears after your first message.".to_string()
        }
        _ => return None,
    };
    Some(text)
}

/// In the chat view an empty tab may mean the agent is asking something in its terminal.
fn stuck(app: &App) -> Option<&'static str> {
    let pane = app.panes.get(app.focused)?;
    let waiting = pane.agent_session.is_none()
        || (app.panel.session.inventory_loaded_at.is_some()
            && !app.panel.session.inventory.log_found);
    let reads = matches!(
        pane.kind,
        crate::pane::Kind::Claude | crate::pane::Kind::Codex
    );
    (reads && waiting && app.layout == crate::app::Layout::Chat).then_some(
        "Still empty? Switch this pane to Terminal: the agent may be waiting for an answer there.",
    )
}

/// A section's title, icon and colour.
fn section(kind: ChatCard) -> (&'static str, icons::Icon, Ink) {
    match kind {
        ChatCard::Todo => ("To-do", icons::TOOL_TODO, Ink::Done),
        ChatCard::Connectors => ("Connectors", icons::PLUG, Ink::Working),
        ChatCard::Files => ("Files", icons::FILE, Ink::Needs),
        ChatCard::Skills => ("Skills", icons::NAV_SKILLS, Ink::Accent),
        ChatCard::Artifacts => ("Artifacts", icons::LAYOUT, Ink::Done),
        ChatCard::Pulls => ("Pull requests", icons::PR_OPEN, Ink::Accent),
        ChatCard::Helpers => ("Helpers", icons::TOOL_AGENT, Ink::Working),
        ChatCard::Commands => ("Commands", icons::TERMINAL, Ink::Text2),
        ChatCard::Ports => ("Dev ports", icons::PLUG, Ink::Text2),
    }
}

const THREE_ACROSS: f32 = 340.0;
const FOUR_ACROSS: f32 = 520.0;
const HEAD: f32 = 44.0;
const HEAD_COMPACT: f32 = 38.0;
const HEAD_LEFT: f32 = 20.0;
/// What the count chip takes beside its number.
const CHIP_SIDES: f32 = 14.0;

/// One foldable card: its icon and title, a count, and its content.
fn card(
    look: &Look,
    state: &SessionState,
    kind: ChatCard,
    count: String,
    warn: bool,
    content: Column<'static, Msg>,
) -> Element<'static, Msg> {
    let (title, icon, ink) = section(kind);
    let folded = state.ui.folded.contains(&kind);
    let mut head = row![
        ui::inventory::section_mark(look, icon, ink, false),
        container(ui::line(look, Role::Label, Ink::Text, title)).width(Length::Fill),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    if warn && folded {
        head = head.push(ui::icon_ink(
            look,
            icons::CIRCLE_ALERT,
            ui::tokens::ICON_SM,
            Ink::Needs,
        ));
    }
    // The menu button's own place, so it covers nothing when the pointer brings it.
    head = head.push(Space::new().width(Length::Fixed(ui::tokens::H_SM)));
    let mut tools_right = ui::tokens::SP3 + ui::tokens::ICON_SM + ui::tokens::SP2;
    if !count.is_empty() {
        let font = Some(ui::fonts::ui_medium());
        tools_right += ui::text_width(&count, Role::Secondary, font) + CHIP_SIDES + ui::tokens::SP2;
        head = head.push(ui::inventory::count_chip(look, count));
    }
    head = head.push(ui::icon_ink(
        look,
        if folded {
            icons::CHEVRON_RIGHT
        } else {
            icons::CHEVRON_DOWN
        },
        ui::tokens::ICON_SM,
        Ink::Text3,
    ));
    let tall = if state.ui.compact { HEAD_COMPACT } else { HEAD };
    let head = ui::inventory::card_head(
        look,
        head,
        tall,
        HEAD_LEFT,
        Msg::InChat(InChatMsg::Fold(kind)),
    );
    let head = iced::widget::hover(head, card_tools(look, kind, tools_right));
    let mut body = column![head];
    if !folded {
        let inset = Padding {
            top: 0.0,
            right: ui::tokens::SP2,
            bottom: ui::tokens::SP2,
            left: ui::tokens::SP2,
        };
        body = body.push(container(content).padding(inset));
    }
    ui::card_raised(look, body)
        .padding(0)
        .width(Length::Fill)
        .into()
}

/// The grip and the menu of a card's header, shown while the pointer is on it.
fn card_tools(look: &Look, kind: ChatCard, right: f32) -> Element<'static, Msg> {
    let grip = mouse_area(ui::icon_ink(
        look,
        icons::GRIP,
        ui::tokens::ICON_SM,
        Ink::Text3,
    ))
    .on_press(Msg::InChat(InChatMsg::DragStart(kind)))
    .interaction(iced::mouse::Interaction::Grab);
    let more = ui::icon_btn(
        look,
        icons::MORE,
        "Move this card",
        ui::IconSize::Sm,
        false,
        Some(Msg::InChat(InChatMsg::CardMenu(kind))),
    );
    row![grip, Space::new().width(Length::Fill), more]
        .padding(Padding::ZERO.right(right))
        .height(Length::Fill)
        .align_y(Alignment::Center)
        .into()
}

/// A row that slides in or glows when the agent has just added or touched it, with its live dot.
fn live_row(
    look: &Look,
    state: &SessionState,
    key: &str,
    row: ui::list::ListRow<'static, Msg>,
) -> Element<'static, Msg> {
    let moved = state.ui.moved(key);
    let row = match moved {
        Some((at, _)) => row.trailing(ui::live::ping(look, at)),
        None => row,
    };
    ui::live::arrived(look, row, moved)
}

/// The sentence above the tiles, on a card of its own.
fn boxed_note(look: &Look, text: String) -> Element<'static, Msg> {
    ui::card_raised(look, ui::tc(look, Role::Secondary, Ink::Text2, text))
        .padding(ui::tokens::SP3)
        .width(Length::Fill)
        .into()
}

/// A card's sentence when it has nothing to list.
fn empty(look: &Look, sentence: &'static str) -> Element<'static, Msg> {
    container(ui::empty_line(look, sentence))
        .padding([ui::tokens::SP1, ui::tokens::SP3])
        .into()
}

/// The local time of day, with the date when it was not today; nothing for a record without one.
fn clock(at_ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(at_ms)
        .filter(|_| at_ms > 0)
        .map(|at| {
            let at = at.with_timezone(&chrono::Local);
            let today = at.date_naive() == chrono::Local::now().date_naive();
            at.format(if today { "%H:%M" } else { "%-d %b %H:%M" })
                .to_string()
        })
        .unwrap_or_default()
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
