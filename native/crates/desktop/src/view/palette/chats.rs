//! The search parts of the palette: the kinds and filters, a chat's row, and the preview of the chosen chat.

use super::{send, LEAD};
use crate::app::palette::chats::{chosen, FilterMenu, Kinds, SearchMsg, AGENTS};
use crate::app::palette::{CommandMsg, Palette, CHAT_ROW_HEIGHT, FILTERS_HEIGHT};
use crate::app::{App, Msg};
use crate::pane::Kind;
use crate::ui::{self, Ink, Look, Role};
use crate::view::home_marks::agent_mark;
use chrono::{Local, TimeZone};
use dawsha_sessions::search::{fold, Hit};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::text::{LineHeight, Span, Wrapping};
use iced::widget::{column, container, mouse_area, rich_text, row, scrollable, span, Space};
use iced::{Element, Length, Padding};

/// The width of the preview beside the list.
pub(super) const PREVIEW_WIDTH: f32 = 362.0;
/// Letters of the matching line in a row.
const ROW_LETTERS: usize = 96;
const MENU_WIDTH: f32 = 220.0;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

fn ask(message: SearchMsg) -> Msg {
    send(CommandMsg::Chats(message))
}

fn kind_of(agent: &str) -> Kind {
    match agent {
        "codex" => Kind::Codex,
        "agy" => Kind::Antigravity,
        _ => Kind::Claude,
    }
}

fn agent_word(agent: &str) -> &'static str {
    AGENTS
        .iter()
        .find(|(id, _)| *id == agent)
        .map_or("Claude", |(_, word)| word)
}

fn arabic(text: &str) -> bool {
    text.chars()
        .find(|c| c.is_alphabetic())
        .is_some_and(|c| ('\u{0590}'..='\u{08ff}').contains(&c))
}

fn has_arabic(text: &str) -> bool {
    text.chars().any(|c| ('\u{0600}'..='\u{08ff}').contains(&c))
}

/// "Today", "Yesterday", the weekday within a week, else the day and month.
pub(super) fn day_word(at: i64) -> String {
    let today = crate::view::resume::start_of_today();
    let Some(time) = Local.timestamp_millis_opt(at).single() else {
        return String::new();
    };
    if at >= today {
        "Today".into()
    } else if at >= today - DAY_MS {
        "Yesterday".into()
    } else if at >= today - 6 * DAY_MS {
        time.format("%A").to_string()
    } else {
        time.format("%-d %b").to_string()
    }
}

/// `text` with the matched words marked.
fn marked<'a>(
    look: &Look,
    role: Role,
    ink: iced::Color,
    lead: &str,
    text: &str,
    terms: &[String],
) -> Vec<Span<'a, ()>> {
    let (_, _, font) = role.metrics();
    let font = if has_arabic(text) {
        ui::fonts::arabic()
    } else {
        font
    };
    let mut spans: Vec<Span<'a, ()>> = Vec::new();
    if !lead.is_empty() {
        spans.push(span(lead.to_string()).color(ink).font(font));
    }
    let mut from = 0;
    for range in fold::marks(text, terms) {
        if range.start < from {
            continue;
        }
        spans.push(
            span(text[from..range.start].to_string())
                .color(ink)
                .font(font),
        );
        spans.push(
            span(text[range.clone()].to_string())
                .color(look.needs_ink)
                .background_maybe((!has_arabic(text)).then_some(look.needs_soft))
                .font(font),
        );
        from = range.end;
    }
    spans.push(span(text[from..].to_string()).color(ink).font(font));
    spans
}

fn rich<'a>(role: Role, spans: Vec<Span<'a, ()>>) -> iced::widget::text::Rich<'a, (), Msg> {
    let (size, line, _) = role.metrics();
    rich_text(spans)
        .size(size)
        .line_height(LineHeight::Absolute(line.into()))
}

fn who(hit: &Hit) -> String {
    if hit.role == "user" {
        "You: ".into()
    } else {
        format!("{}: ", agent_word(&hit.agent))
    }
}

fn project_name(app: &App, id: &str) -> String {
    crate::app::sidebar::projects(app)
        .into_iter()
        .find(|project| project.id == id)
        .map_or_else(String::new, |project| project.name)
}

/// The name the owner gave the chat, else the one in the index.
fn title_of(app: &App, hit: &Hit) -> String {
    app.settings
        .care
        .kept(&hit.agent, &hit.session)
        .and_then(|(name, _)| name)
        .unwrap_or_else(|| hit.title.clone())
}

/// A chat's two lines: its name, project and day, over the line that matched.
pub(super) fn chat_row<'a>(
    app: &App,
    look: &Look,
    hit: &Hit,
    number: usize,
    terms: &[String],
    width: f32,
) -> Element<'a, Msg> {
    let title = ui::fit_width(
        &title_of(app, hit),
        (width - 250.0).max(80.0),
        Role::CardTitle,
        None,
    );
    let top = row![
        container(ui::line(look, Role::CardTitle, Ink::Text, title))
            .width(Length::Fill)
            .clip(true),
        ui::line(
            look,
            Role::Secondary,
            Ink::Text2,
            project_name(app, &hit.project)
        ),
        container(ui::line(
            look,
            Role::Secondary,
            Ink::Text2,
            day_word(hit.at)
        ))
        .width(Length::Fixed(72.0))
        .align_x(Horizontal::Right),
    ]
    .spacing(ui::tokens::SP3)
    .align_y(Vertical::Center);
    let (line, _) = fold::snippet(&hit.text, terms, ROW_LETTERS);
    let lead = if arabic(&line) {
        String::new()
    } else {
        who(hit)
    };
    let spans = marked(look, Role::Secondary, look.p.text2, &lead, &line, terms);
    let second = container(rich(Role::Secondary, spans).wrapping(Wrapping::None))
        .width(Length::Fill)
        .align_x(if arabic(&line) {
            Horizontal::Right
        } else {
            Horizontal::Left
        })
        .clip(true);
    let content = row![
        container(agent_mark(look, kind_of(&hit.agent), app.settings.theme))
            .width(Length::Fixed(LEAD)),
        column![top, second].spacing(ui::tokens::SP_H),
    ]
    .spacing(ui::tokens::SP3);
    mouse_area(ui::palette::result_face(CHAT_ROW_HEIGHT, content))
        .interaction(iced::mouse::Interaction::Pointer)
        .on_press(send(CommandMsg::Run(number)))
        .into()
}

fn chip<'a>(look: &Look, label: &'static str, on: bool, message: Msg) -> Element<'a, Msg> {
    let kind = if on {
        ui::Kind::Default
    } else {
        ui::Kind::Ghost
    };
    ui::btn(look, kind, label)
        .size(ui::Size::Sm)
        .on_press(message)
        .into()
}

fn picker<'a>(
    look: &Look,
    label: String,
    open: bool,
    menu: FilterMenu,
    items: Vec<(String, Msg)>,
) -> Element<'a, Msg> {
    let anchor = ui::btn(look, ui::Kind::Default, label)
        .size(ui::Size::Sm)
        .trailing(ui::icons::CHEVRON_DOWN)
        .on_press(ask(SearchMsg::Menu((!open).then_some(menu))));
    let list = open.then(|| {
        let rows = items
            .into_iter()
            .map(|(words, message)| {
                ui::btn(look, ui::Kind::Ghost, words)
                    .size(ui::Size::Sm)
                    .on_press(message)
                    .into()
            })
            .collect();
        ui::dropdown::dropdown_panel(look, MENU_WIDTH, rows)
    });
    ui::dropdown::dropdown(anchor, list, ask(SearchMsg::Menu(None)))
}

/// The kinds on the left and the project and agent filters on the right.
pub(super) fn filters<'a>(app: &App, look: &Look, state: &Palette) -> Element<'a, Msg> {
    let search = &state.search;
    let mut content = row![].spacing(ui::tokens::SP1).align_y(Vertical::Center);
    for (kind, label) in Kinds::ALL {
        content = content.push(chip(
            look,
            label,
            search.kind == kind,
            ask(SearchMsg::Kind(kind)),
        ));
    }
    let mut projects = vec![("All projects".to_string(), ask(SearchMsg::Project(None)))];
    projects.extend(
        crate::app::sidebar::projects(app)
            .into_iter()
            .filter(|project| !project.id.is_empty())
            .map(|project| {
                let chosen = (project.id, project.name.clone());
                (project.name, ask(SearchMsg::Project(Some(chosen))))
            }),
    );
    let mut agents = vec![("Any agent".to_string(), ask(SearchMsg::Agent(None)))];
    agents.extend(
        AGENTS
            .iter()
            .map(|(id, word)| ((*word).to_string(), ask(SearchMsg::Agent(Some(*id))))),
    );
    let project = search
        .project
        .as_ref()
        .map_or_else(|| "All projects".to_string(), |(_, name)| name.clone());
    let agent = search.agent.map_or("Any agent", agent_word).to_string();
    content = content
        .push(Space::new().width(Length::Fill))
        .push(picker(
            look,
            project,
            search.menu == Some(FilterMenu::Project),
            FilterMenu::Project,
            projects,
        ))
        .push(picker(
            look,
            agent,
            search.menu == Some(FilterMenu::Agent),
            FilterMenu::Agent,
            agents,
        ));
    container(content)
        .height(Length::Fixed(FILTERS_HEIGHT))
        .padding(Padding {
            left: ui::tokens::SP4 + 2.0,
            right: ui::tokens::SP4 + 2.0,
            bottom: ui::tokens::SP3,
            ..Padding::ZERO
        })
        .into()
}

fn when_line(app: &App, hit: &Hit) -> String {
    let time = Local
        .timestamp_millis_opt(hit.at)
        .single()
        .map(|time| time.format("%H:%M").to_string())
        .unwrap_or_default();
    let open = crate::app::resume_picker::open_pane(app, &hit.session).is_some();
    let state = if open { "Open" } else { "Closed" };
    let messages = if hit.messages == 1 {
        "1 message".to_string()
    } else {
        format!("{} messages", hit.messages)
    };
    format!("{}, {time}. {state}, {messages}.", day_word(hit.at))
}

fn said<'a>(look: &Look, role: &str, text: &str, terms: &[String]) -> Element<'a, Msg> {
    let words = rich(
        Role::Body,
        marked(look, Role::Body, look.p.text, "", text, terms),
    );
    let side = if arabic(text) {
        Horizontal::Right
    } else {
        Horizontal::Left
    };
    if role != "user" {
        return container(words).width(Length::Fill).align_x(side).into();
    }
    let bubble = ui::bubble(look, words, PREVIEW_WIDTH * 0.84);
    container(bubble)
        .width(Length::Fill)
        .align_x(Horizontal::Right)
        .into()
}

/// The chosen chat: who, when, the messages around the match and the two buttons.
pub(super) fn preview<'a>(
    app: &App,
    look: &Look,
    state: &Palette,
    height: f32,
    terms: &[String],
) -> Option<Element<'a, Msg>> {
    let hit = chosen(state)?;
    let head = row![
        agent_mark(look, kind_of(&hit.agent), app.settings.theme),
        ui::line(look, Role::CardTitle, Ink::Text, title_of(app, hit)),
    ]
    .spacing(ui::tokens::SP3)
    .align_y(Vertical::Center);
    let mut messages = column![].spacing(ui::tokens::SP3);
    let search = &state.search;
    if search.lines.is_empty() {
        let (text, _) = fold::snippet(&hit.text, terms, 400);
        messages = messages.push(said(look, &hit.role, &text, terms));
    }
    for line in &search.lines {
        // A long message is cut around its match, so the match is what shows.
        let near = line.seq == hit.seq;
        let text = if near {
            fold::snippet(&line.text, terms, 600).0
        } else {
            ui::fit_text(&line.text, 400)
        };
        messages = messages.push(said(look, &line.role, &text, terms));
    }
    let buttons = row![
        ui::btn(look, ui::Kind::Primary, "Resume here").on_press(ask(SearchMsg::Resume)),
        ui::btn(
            look,
            ui::Kind::Default,
            if search.full { "Show less" } else { "Read it" },
        )
        .on_press(ask(SearchMsg::ReadIt)),
    ]
    .spacing(ui::tokens::SP2);
    let body = column![
        head,
        ui::line(look, Role::Secondary, Ink::Text2, when_line(app, hit)),
        scrollable(messages)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            ))
            .height(Length::Fill),
        buttons,
    ]
    .spacing(ui::tokens::SP3);
    Some(
        container(body)
            .width(Length::Fixed(PREVIEW_WIDTH))
            .height(Length::Fixed(height))
            .padding(Padding::from([ui::tokens::SP4, ui::tokens::SP4 + 2.0]))
            .into(),
    )
}
