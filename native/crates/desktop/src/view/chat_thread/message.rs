//! One message of the thread: the bubble of the person, the agent's reply, a divider and the log's quiet notices.

use super::{diagram, msg, Draw};
use crate::app::chat_view::{diagrams::ends_with_diagram, ChatViewMsg};
use crate::app::sessions::SessionsMsg;
use crate::app::Msg;
use crate::chat::{RowKind, ShownRow as ThreadRow};
use crate::chat_thread::{fold_key, time_label};
use crate::file_links::{cached_segments, FileRef};
use crate::ui::chat_text::{self, Ctx, Marks, Scale, PLAIN, REPLY};
use crate::ui::{self, chat_rows, Ink, Kind, Role};
use dawsha_chat::Turn;
use iced::alignment::Alignment;
use iced::widget::{column, container, row, Column, Row, Space};
use iced::{Element, Length};

const GOT_HEIGHT: f32 = 220.0;
/// The most lines of a message shown while it is on its way.
const SENDING_LINES: usize = 12;

pub(super) fn of(
    draw: &Draw<'_>,
    place: usize,
    row: &ThreadRow,
    turn: Option<&Turn>,
) -> Element<'static, Msg> {
    match row.kind {
        RowKind::Divider => divider(draw, place, row),
        RowKind::Notice => notice(draw, place, row, turn),
        RowKind::User => mine(draw, place, row, turn),
        _ => reply(draw, place, row, turn),
    }
}

/// Where the chat changed hands, with what the agent was given folded under it.
fn divider(draw: &Draw<'_>, place: usize, row: &ThreadRow) -> Element<'static, Msg> {
    let look = &draw.look;
    let line = ui::t(look, Role::Caption, row.text.to_string());
    let mut before = 0;
    let stretch = draw.app.chat.stretches.iter().position(|stretch| {
        let here = before == place && stretch.divider.is_some();
        before += usize::from(stretch.divider.is_some()) + stretch.turns.len();
        here
    });
    let Some(got) = stretch.and_then(|at| Some((at, draw.app.chat.got.get(&at)?))) else {
        return iced::widget::center_x(line).into();
    };
    let key = format!("got-{}", got.0);
    let open = draw.app.chat.view.open.contains(&key);
    let words = if open {
        "hide what it got"
    } else {
        "see what it got"
    };
    let toggle = chat_rows::text_link(
        look,
        words.to_string(),
        msg(ChatViewMsg::Toggle(key.clone())),
    );
    let head = iced::widget::center_x(
        row![line, toggle]
            .spacing(ui::tokens::SP2)
            .align_y(Alignment::Center),
    );
    let Some(since) = draw.app.chat.view.folded(&key, open) else {
        return head.into();
    };
    let text = ui::t(look, Role::MonoSm, got.1.clone());
    let got = container(ui::scroll_fit(look, text, GOT_HEIGHT))
        .padding(iced::Padding::ZERO.top(ui::tokens::SP2));
    column![head, ui::fold::fold(got, None, since, open)].into()
}

/// A message that was just typed into the agent, until the agent's log shows it.
pub(super) fn sending(
    look: &ui::Look,
    text: &str,
    since: std::time::Instant,
) -> Element<'static, Msg> {
    let mut words: String = text
        .lines()
        .take(SENDING_LINES)
        .collect::<Vec<_>>()
        .join("\n");
    if text.lines().count() > SENDING_LINES {
        words.push_str("\n…");
    }
    let said = ui::tc(look, Role::Body, Ink::Text2, ui::isolate(&words));
    let note = ui::tc(look, Role::Caption, Ink::Text3, "Sending…");
    let body = column![said, note]
        .spacing(ui::tokens::SP1)
        .align_x(Alignment::End);
    ui::shift::arrive(
        container(chat_rows::bubble(look, body)).align_right(Length::Fill),
        since,
        ui::motion::ARRIVE,
        ui::shift::Way::Below(ui::motion::ARRIVE_RISE),
    )
}

/// The message's text as blocks, folded to its start when it is long.
fn words(
    draw: &Draw<'_>,
    place: usize,
    row: &ThreadRow,
    (scale, fill): (Scale, bool),
    text: &str,
) -> Element<'static, Msg> {
    let view = &draw.app.chat.view;
    let session = row.session.map_or(0, |session| session.0);
    let key = fold_key(session, place);
    let (head, hidden) = draw.fold(place, text);
    let open = view.open.contains(&key);
    if hidden == 0 {
        return formatted(draw, place, (scale, fill), row.text, &view.doc(text));
    }
    let body = match view.folded(&key, open) {
        Some(since) => {
            // Its closed start is only measured, so its text must not take a number for selecting.
            let start = since
                .filter(|since| ui::motion::moving(*since, ui::motion::FOLD))
                .map(|_| blocks(draw, place, (scale, fill), row.text, &view.doc(head), None));
            let whole = formatted(draw, place, (scale, fill), row.text, &view.doc(text));
            ui::fold::fold(whole, start, since, open)
        }
        None => formatted(draw, place, (scale, fill), row.text, &view.doc(head)),
    };
    let label = if open {
        "Show less".to_string()
    } else {
        let lines = if hidden == 1 { "line" } else { "lines" };
        format!("Show {hidden} more {lines}")
    };
    let toggle = chat_rows::text_link(&draw.look, label, msg(ChatViewMsg::Toggle(key)));
    column![body, toggle].spacing(ui::tokens::SP1).into()
}

/// Blocks with this row's links and find matches. `whole` is the row's full text, which its file links are kept by.
pub(super) fn formatted(
    draw: &Draw<'_>,
    place: usize,
    (scale, fill): (Scale, bool),
    whole: &str,
    doc: &[dawsha_chat::markdown::Block],
) -> Element<'static, Msg> {
    let select = Some(&draw.selecting);
    blocks(draw, place, (scale, fill), whole, doc, select)
}

fn blocks(
    draw: &Draw<'_>,
    place: usize,
    (scale, fill): (Scale, bool),
    whole: &str,
    doc: &[dawsha_chat::markdown::Block],
    select: Option<&ui::select_text::Selecting>,
) -> Element<'static, Msg> {
    let folder = draw.folder.clone().unwrap_or_default();
    let files: Vec<(String, FileRef)> = draw
        .folder
        .as_deref()
        .and_then(|folder| cached_segments(&draw.app.file_link_cache, folder, whole))
        .into_iter()
        .flatten()
        .filter_map(|segment| Some((segment.text.clone(), segment.link.clone()?)))
        .collect();
    let links = |run: &str| links_in(run, &files, &folder);
    let find = draw.app.chat.view.find.as_ref();
    let current = find.and_then(|find| find.found.get(find.current));
    let marks = Marks::new(
        find.map_or_else(String::new, |find| find.query.trim().to_string()),
        current.filter(|(row, _)| *row == place).map(|(_, at)| *at),
    );
    let web = |url| Msg::Sessions(SessionsMsg::OpenLink(url));
    let copy = |text| msg(ChatViewMsg::Copy(text));
    let picture = |lang: &str, text: &str| diagram::block(draw, lang, text);
    let dim = draw.dim_from.is_some_and(|from| place >= from);
    let ctx = Ctx {
        look: &draw.look,
        ink: if dim { Ink::Text3 } else { Ink::Text },
        scale,
        fill,
        room: draw.room,
        links: &links,
        web: &web,
        local: &|_| None,
        copy: &copy,
        diagram: &picture,
        marks: &marks,
        select,
    };
    chat_text::blocks(&ctx, doc)
}

/// Where a run names a project file or a web address.
fn links_in(run: &str, files: &[(String, FileRef)], folder: &str) -> Vec<(usize, usize, Msg)> {
    let mut found: Vec<(usize, usize, Msg)> = Vec::new();
    for (token, file) in files {
        for (start, part) in run.match_indices(token.as_str()) {
            let click = Msg::FileLinkClick(folder.to_string(), file.clone());
            found.push((start, start + part.len(), click));
        }
    }
    let at = |place: usize| run.char_indices().nth(place).map_or(run.len(), |c| c.0);
    for link in crate::web_links::plain(run) {
        let click = Msg::Sessions(SessionsMsg::OpenLink(link.url));
        found.push((at(link.start), at(link.end), click));
    }
    found
}

pub(super) fn pictures(draw: &Draw<'_>, row: &ThreadRow) -> Option<Element<'static, Msg>> {
    let look = &draw.look;
    let mut body = Column::new().spacing(ui::tokens::SP2);
    let mut any = false;
    for error in row.image_errors {
        let label = if error.contains("outside") || error.contains("Network") {
            "Image not shown: it is outside this project"
        } else {
            "Image not available"
        };
        body = body.push(ui::t(look, Role::Caption, label));
        any = true;
    }
    if !row.images.is_empty() {
        let mut images = Row::new()
            .spacing(ui::tokens::SP2)
            .align_y(Alignment::Center);
        let single = row.images.len() == 1 && row.kind != RowKind::Tool;
        for (image_index, handle) in row.image_indices.iter().zip(&row.images) {
            if let (Some(session), Some(turn_index)) = (row.session, row.turn_index) {
                let picture = if single {
                    ui::image_in_thread(look, handle.clone())
                } else {
                    ui::image_thumbnail_handle(look, handle.clone())
                };
                images = images.push(ui::content_button(
                    look,
                    Kind::Ghost,
                    picture,
                    Msg::ChatLightboxOpen(session, turn_index, *image_index),
                ));
            }
        }
        body = body.push(images.wrap());
        any = true;
    }
    any.then(|| body.into())
}

fn bell(draw: &Draw<'_>, id: &str) -> Option<Element<'static, Msg>> {
    let watched = draw.app.chat.view.watched.iter().any(|held| held == id);
    if !watched && draw.watchable.as_deref() != Some(id) {
        return None;
    }
    let tip = if watched {
        "You'll be told when this is done. Click to cancel."
    } else {
        "Tell me when this is done"
    };
    Some(ui::icon_btn(
        &draw.look,
        ui::icons::BELL,
        tip,
        ui::IconSize::Sm,
        watched,
        Some(msg(ChatViewMsg::Bell(id.to_string()))),
    ))
}

fn mine(
    draw: &Draw<'_>,
    place: usize,
    row_: &ThreadRow,
    turn: Option<&Turn>,
) -> Element<'static, Msg> {
    let mut inner = Column::new().spacing(ui::tokens::SP2);
    if !row_.text.is_empty() {
        inner = inner.push(words(draw, place, row_, (PLAIN, false), row_.text));
    }
    if let Some(found) = pictures(draw, row_) {
        inner = inner.push(found);
    }
    if let Some(note) = shortened(draw, turn) {
        inner = inner.push(note);
    }
    let bubble = chat_rows::bubble(&draw.look, inner);
    let id = turn.map_or("", |turn| turn.id.as_str());
    let mut line = row![Space::new().width(Length::Fill)]
        .spacing(ui::tokens::SP1)
        .align_y(Alignment::Center);
    if let Some(bell) = bell(draw, id).filter(|_| !id.is_empty()) {
        line = line.push(bell);
    }
    let shown: Element<'static, Msg> = container(line.push(bubble))
        .padding(iced::Padding::ZERO.top(ui::tokens::SP3))
        .into();
    match turn {
        Some(turn) => ui::hover_actions(
            shown,
            crate::view::rewind::actions(draw.app, &draw.look, &turn.id, turn.at, row_.text),
        ),
        None => shown,
    }
}

fn reply(
    draw: &Draw<'_>,
    place: usize,
    row_: &ThreadRow,
    turn: Option<&Turn>,
) -> Element<'static, Msg> {
    let mut body = Column::new().spacing(ui::tokens::SP2).width(Length::Fill);
    if !row_.text.is_empty() {
        body = body.push(words(draw, place, row_, (REPLY, true), row_.text));
    }
    if let Some(found) = pictures(draw, row_) {
        body = body.push(found);
    }
    if let Some(note) = shortened(draw, turn) {
        body = body.push(note);
    }
    let body: Element<'static, Msg> = match who(draw, place, row_) {
        Some(who) => column![who, body].spacing(2).into(),
        None => body.into(),
    };
    if row_.text.is_empty() {
        return body;
    }
    with_copy(draw, body, row_, turn)
}

/// The agent's mark and name over its message, in a chat that several agents share.
fn who(draw: &Draw<'_>, place: usize, row_: &ThreadRow) -> Option<Element<'static, Msg>> {
    let session = row_.session.filter(|_| draw.relay)?;
    let place = place.checked_sub(draw.skipped)?;
    // A name stands once over a turn, not again after each of its tools.
    let earlier = draw.rows.get(..place)?.iter().rev();
    let mut turn = earlier.take_while(|r| matches!(r.kind, RowKind::Reply | RowKind::Tool));
    if turn.any(|r| r.kind == RowKind::Reply && r.session == row_.session) {
        return None;
    }
    let stretches = &draw.app.chat.stretches;
    let kind = stretches.iter().find(|s| s.session == session)?.kind;
    let local = draw.app.chat.running.get(&session);
    let local = local.is_some_and(|c| c.model.maker == dawsha_models::Maker::Local);
    let maker = crate::model_list::maker_of(kind, local);
    let (letter, bg, fg) = crate::theme::maker_mark(maker, draw.app.settings.theme);
    let name = row_.who.to_string();
    Some(chat_rows::who(&draw.look, letter, (bg, fg), name))
}

fn shortened(draw: &Draw<'_>, turn: Option<&Turn>) -> Option<Element<'static, Msg>> {
    turn.filter(|turn| turn.truncated)?;
    let words = "Shortened: the rest of this message is not shown here.";
    Some(ui::tc(&draw.look, Role::Body, Ink::Text2, words).into())
}

/// Copy and the time, shown over a reply under the pointer.
fn with_copy(
    draw: &Draw<'_>,
    body: Element<'static, Msg>,
    row_: &ThreadRow,
    turn: Option<&Turn>,
) -> Element<'static, Msg> {
    let look = &draw.look;
    let copy = ui::icon_btn(
        look,
        ui::icons::COPY,
        "Copy",
        ui::IconSize::Sm,
        false,
        Some(msg(ChatViewMsg::Copy(row_.text.to_string()))),
    );
    let mut over = column![container(copy).align_right(Length::Fill)].height(Length::Fill);
    if let Some(time) = turn.and_then(|turn| turn.at).and_then(time_label) {
        let time = ui::line(look, Role::Caption, Ink::Text3, time);
        let time = container(time).align_bottom(Length::Fill);
        over = over.push(match ends_with_diagram(draw.app, row_.text) {
            true => time.align_left(Length::Fill),
            false => time.align_right(Length::Fill),
        });
    }
    iced::widget::hover(body, over)
}

/// "Stopped", or "Conversation compacted" with the summary folded away.
fn notice(
    draw: &Draw<'_>,
    place: usize,
    row_: &ThreadRow,
    turn: Option<&Turn>,
) -> Element<'static, Msg> {
    let look = &draw.look;
    let ink = match turn.and_then(|turn| turn.notice) {
        Some(dawsha_chat::NoticeKind::Error) => Ink::Danger,
        _ => Ink::Text2,
    };
    let line = ui::select_text::line(look, ink, row_.text.to_string(), draw.selecting.take());
    let Some(detail) = turn
        .map(|turn| turn.detail.as_str())
        .filter(|d| !d.is_empty())
    else {
        return line;
    };
    let session = row_.session.map_or(0, |session| session.0);
    let key = format!("n:{session}:{place}");
    let open = draw.app.chat.view.open.contains(&key);
    let label = if open { "Hide summary" } else { "Show summary" };
    let since = draw.app.chat.view.folded(&key, open);
    let toggle = chat_rows::text_link(look, label.to_string(), msg(ChatViewMsg::Toggle(key)));
    let body = column![line, toggle].spacing(ui::tokens::SP1);
    let Some(since) = since else {
        return body.into();
    };
    let doc = draw.app.chat.view.doc(detail);
    let detail = container(formatted(draw, place, (REPLY, true), detail, &doc))
        .padding(iced::Padding::ZERO.top(ui::tokens::SP1));
    column![body, ui::fold::fold(detail, None, since, open)].into()
}
