//! The In this chat tab: what the focused session planned, used and started, one foldable section per kind.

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
use crate::plan_file::inside;
use crate::theme::Palette;
use crate::ui::{self, icons, Ink, Look, Role};
use iced::widget::{column, container, mouse_area, row, Column, Space};
use iced::{Alignment, Element, Length, Padding};

/// The body of the In this chat tab.
pub(in crate::view) fn in_chat_body(app: &App, p: Palette, width: f32) -> Element<'_, Msg> {
    let look = Look::new(p);
    let state = &app.panel.session;
    let mut body = Column::new().spacing(ui::tokens::SP4);
    let note = note(app);
    let waiting = note.is_some();
    for text in note.into_iter().chain(stuck(app).map(str::to_string)) {
        body = body.push(quiet(&look, text));
    }
    for error in [&state.inventory_error, &state.workers_error]
        .into_iter()
        .flatten()
    {
        body = body.push(inset(ui::tc(
            &look,
            Role::Secondary,
            Ink::Danger,
            error.clone(),
        )));
    }
    if state.inventory.truncated {
        body = body.push(quiet(
            &look,
            "Still reading this long log. The lists fill in as it goes.".to_string(),
        ));
    }
    if !supported(app) {
        return body.into();
    }
    let helpers = helpers::helpers(state);
    let empty = crate::panel::nothing_yet(
        &app.settings.sessions.chat_order,
        &state.inventory,
        app.chat.todo.is_some(),
        helpers.total(),
        ports::session_ports(app).len(),
    );
    // With nothing read yet and nothing to show, the sentences above are all there is to say.
    if waiting && empty.len() == app.settings.sessions.chat_order.len() {
        return body.into();
    }
    let running = (helpers.running, helpers.total());
    if let Some(line) = tiles::counts(app, &look, running, &empty) {
        body = body.push(line);
    }
    body = body.push(sections(app, &look, helpers, &empty, width));
    if !empty.is_empty() {
        body = body.push(nothing_line(app, &look, &empty));
    }
    body = body.push(inset(
        ui::btn(&look, ui::Kind::Default, "Continue in a new session")
            .size(ui::Size::Xs)
            .fill()
            .on_press(Msg::InChat(InChatMsg::Continue)),
    ));
    let dragging = state.ui.drag.is_some();
    let body = ui::on_release_anywhere(body, dragging.then_some(Msg::InChat(InChatMsg::Drop)));
    ui::on_escape_maybe(body, dragging.then_some(Msg::InChat(InChatMsg::DragCancel)))
}

/// The sections that have something, in the order the person keeps them.
fn sections<'a>(
    app: &'a App,
    look: &Look,
    helpers: helpers::Helpers,
    nothing: &[ChatCard],
    width: f32,
) -> Column<'a, Msg> {
    let state = &app.panel.session;
    let folder = folder(app);
    let order = &app.settings.sessions.chat_order;
    let drag = state.ui.drag;
    let place = |wanted: ChatCard| order.iter().position(|each| *each == wanted);
    let narrow = width < NARROW;
    let mut helpers = Some(helpers);
    let mut list = Column::new().spacing(GAP);
    for kind in order.iter().filter(|kind| !nothing.contains(kind)) {
        let next = match kind {
            ChatCard::Todo => Some(todo::todo_section(app, look)),
            ChatCard::Connectors => Some(connectors::connectors_section(look, state, narrow)),
            ChatCard::Files => Some(files::files_section(look, state, folder)),
            ChatCard::Commands => Some(extra::commands_section(look, state)),
            ChatCard::Skills => Some(lists::skills_section(look, state, folder)),
            ChatCard::Artifacts => Some(lists::artifacts_section(look, state, folder)),
            ChatCard::Pulls => Some(lists::pulls_section(look, state)),
            ChatCard::Helpers => helpers
                .take()
                .map(|found| helpers::helpers_section(look, state, found)),
            ChatCard::Ports => Some(ports::ports_section(app, look)),
        };
        if let Some(next) = next {
            // The line shows the side of the section the dragged one will stand on.
            let target = drag.filter(|(from, over)| over == kind && from != over);
            let below = target.is_some_and(|(from, over)| place(from) < place(over));
            let slot = |marked: bool| -> Element<'_, Msg> { ui::card::drop_slot(look, marked) };
            let section = column![
                slot(target.is_some() && !below),
                container(next).id(iced::widget::Id::new(kind.id())),
                slot(target.is_some() && below),
            ];
            list = list.push(mouse_area(section).on_enter(Msg::InChat(InChatMsg::DragOver(*kind))));
        }
    }
    list
}

/// "Nothing yet: Skills, Artifacts, Dev ports", and the sentence of the name that was pressed.
fn nothing_line<'a>(app: &'a App, look: &Look, empty: &[ChatCard]) -> Element<'a, Msg> {
    use iced::widget::text::Span;
    let mut spans: Vec<Span<'static, ChatCard>> = vec![Span::new("Nothing yet: ")];
    for (at, kind) in empty.iter().enumerate() {
        if at > 0 {
            spans.push(Span::new(", "));
        }
        let title = title_of(*kind);
        spans.push(
            Span::new(title)
                .color(look.p.text2)
                .underline(true)
                .link(*kind),
        );
    }
    let (size, line, font) = Role::Secondary.metrics();
    let words = iced::widget::text::Rich::with_spans(spans)
        .size(size)
        .font(font)
        .line_height(iced::widget::text::LineHeight::Absolute(line.into()))
        .color(look.p.text3)
        .on_link_click(|kind| Msg::InChat(InChatMsg::Empty(kind)));
    let mut block = column![inset(words)].spacing(ui::tokens::SP2);
    if let Some(kind) = app
        .panel
        .session
        .ui
        .open_empty
        .filter(|kind| empty.contains(kind))
    {
        block = block.push(match kind {
            ChatCard::Todo => todo::nothing(app, look),
            ChatCard::Connectors => connectors::nothing(look),
            ChatCard::Files => quiet(look, "No files read or changed yet.".to_string()),
            ChatCard::Commands => quiet(look, "No commands run yet.".to_string()),
            ChatCard::Skills => quiet(look, "No skills used yet.".to_string()),
            ChatCard::Artifacts => quiet(look, "No artifacts published yet.".to_string()),
            ChatCard::Pulls => quiet(
                look,
                "No pull requests yet. They appear when this chat opens, checks or merges one, or links it."
                    .to_string(),
            ),
            ChatCard::Helpers => quiet(
                look,
                "No helpers started yet. A helper is a sub-agent the session starts for part of the job."
                    .to_string(),
            ),
            ChatCard::Ports => quiet(
                look,
                "No dev servers running in this session. A server you start here shows up with its address."
                    .to_string(),
            ),
        });
    }
    block.into()
}

/// A quiet link on a line of its own: "Show more", "Show all".
fn link_line<'a>(look: &Look, words: String, message: Msg) -> Element<'a, Msg> {
    let ink = look.p.text2;
    let over = look.p.text;
    let words = ui::typo::plain(Role::Secondary, words).font(ui::fonts::ui_medium());
    let link = ui::press::press(words)
        .padding(0)
        .ring(ui::tokens::R_MICRO)
        .on_press(message)
        .words(ink, over);
    inset(link)
}

/// `content` set in to where the words of the headings start.
fn inset<'a>(content: impl Into<Element<'a, Msg>>) -> Element<'a, Msg> {
    container(content)
        .width(Length::Fill)
        .padding([0.0, ui::tokens::SP2])
        .into()
}

/// A plain line of the quiet kind.
fn quiet<'a>(look: &Look, words: String) -> Element<'a, Msg> {
    inset(ui::tc(look, Role::Secondary, Ink::Text3, words))
}

fn folder(app: &App) -> &str {
    app.panes
        .get(app.focused)
        .and_then(|pane| pane.launch.as_ref())
        .map_or("", |launch| launch.cwd.as_str())
}

/// The path inside the project folder, with forward slashes, or nothing when it is outside.
fn supported(app: &App) -> bool {
    app.panes
        .get(app.focused)
        .is_some_and(|pane| pane.kind.agent().is_some())
}

/// Why the sections are empty, when there is a reason to give.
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

/// A section's title.
fn title_of(kind: ChatCard) -> &'static str {
    match kind {
        ChatCard::Todo => "To-do",
        ChatCard::Connectors => "Connectors",
        ChatCard::Files => "Files",
        ChatCard::Skills => "Skills",
        ChatCard::Artifacts => "Artifacts",
        ChatCard::Pulls => "Pull requests",
        ChatCard::Helpers => "Helpers",
        ChatCard::Commands => "Commands",
        ChatCard::Ports => "Dev ports",
    }
}

/// The narrowest panel that writes its longer button words out.
const NARROW: f32 = 340.0;
/// Between two sections, which the drop mark either side of each brings to 16 px.
const GAP: f32 = 12.0;
const HEAD: f32 = 24.0;
const ROW_GAP: f32 = 4.0;

/// One foldable section: its title and count on a line of their own, then its rows. The grip and the arrow show
/// while the pointer is on the heading, and a right press opens the menu that moves it.
fn section(
    look: &Look,
    state: &SessionState,
    kind: ChatCard,
    count: String,
    warn: bool,
    content: Column<'static, Msg>,
) -> Element<'static, Msg> {
    let title = title_of(kind);
    let folded = state.ui.folded.contains(&kind);
    let mut head = row![ui::line(look, Role::Label, Ink::Text, title)]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
    if !count.is_empty() {
        head = head.push(ui::line(look, Role::Secondary, Ink::Text3, count));
    }
    if warn && folded {
        head = head.push(ui::icon_ink(
            look,
            icons::CIRCLE_ALERT,
            ui::tokens::ICON_SM,
            Ink::Needs,
        ));
    }
    head = head.push(Space::new().width(Length::Fill));
    // A folded section keeps its arrow, so it reads as closed without the pointer on it.
    if folded {
        head = head.push(ui::icon_ink(
            look,
            icons::CHEVRON_RIGHT,
            ui::tokens::ICON_SM,
            Ink::Text3,
        ));
    }
    let menu = Msg::InChat(InChatMsg::CardMenu(kind));
    let fill = look.hover;
    let ink = look.p.text;
    let head = ui::press::press(
        container(head)
            .height(Length::Fill)
            .align_y(iced::alignment::Vertical::Center),
    )
    .row()
    .width(Length::Fill)
    .height(Length::Fixed(HEAD))
    .padding([0.0, ui::tokens::SP2])
    .key(("in-chat-head", kind.id()))
    .on_press(Msg::InChat(InChatMsg::Fold(kind)))
    .filled(None, fill, ink, ui::tokens::R_CONTROL);
    let head = iced::widget::hover(head, section_tools(look, kind, folded));
    let head = ui::context_area(head, move |_, _| menu.clone());
    let since = state
        .ui
        .turned
        .filter(|(of, _)| *of == kind)
        .map(|(_, at)| at);
    let body: Element<'static, Msg> = if folded && !state.ui.closing(kind) {
        Space::new().into()
    } else {
        ui::fold::fold(
            container(content).padding(Padding::ZERO.top(ROW_GAP)),
            None,
            since,
            !folded,
        )
    };
    column![head, body].into()
}

/// The grip and the arrow of a heading, shown while the pointer is on it.
fn section_tools(look: &Look, kind: ChatCard, folded: bool) -> Element<'static, Msg> {
    let grip = mouse_area(ui::icon_ink(
        look,
        icons::GRIP,
        ui::tokens::ICON_SM,
        Ink::Text3,
    ))
    .on_press(Msg::InChat(InChatMsg::DragStart(kind)))
    .interaction(iced::mouse::Interaction::Grab);
    let arrow: Element<'static, Msg> = if folded {
        Space::new()
            .width(Length::Fixed(ui::tokens::ICON_SM))
            .into()
    } else {
        ui::icon_ink(look, icons::CHEVRON_DOWN, ui::tokens::ICON_SM, Ink::Text3)
    };
    row![Space::new().width(Length::Fill), grip, arrow]
        .spacing(6)
        .padding(Padding::ZERO.right(ui::tokens::SP2))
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
