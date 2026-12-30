//! Two agents, one file: the chip on a pane's header and the dialog with both changes.

use crate::app::clash::{agent_name, other_name, ClashMsg};
use crate::app::{App, Msg};
use crate::clash::{Found, Side};
use crate::pane::Pane;
use crate::theme::Palette;
use crate::ui::diff::{DiffLine, DiffMark};
use crate::ui::tokens::{SP2, SP3, SP4, SP6};
use crate::ui::{self, Ink, Kind, Look, Role, Tone};
use dawsha_timeline::clash::line_words;
use dawsha_timeline::clash_rows::{Row, RowMark};
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};

const WIDTH: f32 = 960.0;
/// Under this width the two changes stand one above the other.
const STACKS_UNDER: f32 = 720.0;
/// The most rows seen at once in one column.
const ROWS_SEEN: usize = 12;
const STACKED_ROWS_SEEN: usize = 6;
/// Under these widths of a pane the chip is shortened, then moves into the menu.
const SHORT_UNDER: f32 = 640.0;
const MENU_UNDER: f32 = 420.0;

/// The chip's words, whether it is red, and what pressing it sends.
fn warning(app: &App, pane: &Pane, short: bool) -> Option<(String, bool, Msg)> {
    let session = pane.snapshot.session.0;
    let found = app.clash.of(session)?;
    let (_, other) = found.from(session)?;
    let name = other_name(app, pane, other.session);
    let open = Msg::Clash(ClashMsg::Open {
        key: found.key.clone(),
        from: session,
        other: other.session,
    });
    if app.clash.waits(&found.key, session) {
        return Some((format!("Waits for {name}"), false, open));
    }
    if app.clash.waits(&found.key, other.session) {
        return Some((format!("{name} waits for this one"), false, open));
    }
    let hot = !found.shared.is_empty();
    let what = if hot { "Same lines" } else { "Same file" };
    let words = if short {
        what.to_string()
    } else {
        format!("{what} as {name}")
    };
    Some((words, hot, open))
}

/// The chip and its width, when the header has room for one.
pub(super) fn chip<'a>(
    app: &App,
    pane: &Pane,
    look: &Look,
    width: f32,
) -> Option<(Element<'a, Msg>, f32)> {
    if width < MENU_UNDER {
        return None;
    }
    let (words, hot, open) = warning(app, pane, width < SHORT_UNDER)?;
    let tone = if hot { Tone::Error } else { Tone::Neutral };
    let wide = ui::text_width(&words, Role::Caption, None) + 24.0;
    Some((ui::chip(look, tone, words).on_press(open).into(), wide))
}

/// The same warning for the menu of a pane too narrow for the chip.
pub(super) fn menu_item(app: &App, pane: &Pane, width: f32) -> Option<(String, Option<Msg>)> {
    if width >= MENU_UNDER {
        return None;
    }
    let (words, _, open) = warning(app, pane, false)?;
    Some((words, Some(open)))
}

fn sentence(found: &Found) -> String {
    if !found.shared.is_empty() {
        format!(
            "Both changed {}. Whoever saves last wins, and the other change can get lost.",
            line_words(&found.shared)
        )
    } else if found.known {
        "They work in different parts of the file, so nothing is in danger. This is only a note."
            .to_string()
    } else {
        "Both changed this file, but the lines cannot be told apart. This is only a note."
            .to_string()
    }
}

fn drawn(line: &Row) -> DiffLine {
    DiffLine {
        number: line.number,
        text: line.text.clone(),
        spans: Vec::new(),
        mark: match line.mark {
            RowMark::Same => DiffMark::Same,
            RowMark::Added => DiffMark::Added,
            RowMark::Removed => DiffMark::Removed,
        },
        hunk: None,
    }
}

fn side_column<'a>(app: &App, look: &Look, side: &Side, seen: usize) -> Element<'a, Msg> {
    let pane = app
        .panes
        .iter()
        .find(|p| p.snapshot.session.0 == side.session);
    let head = pane.map_or_else(String::new, |pane| {
        format!("{}, {}", app.shown_name(pane), agent_name(pane.kind))
    });
    let body: Element<'a, Msg> = if side.rows.is_empty() {
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            "The lines are not known.",
        )
        .into()
    } else {
        let dark = look.p.bg.r + look.p.bg.g + look.p.bg.b < 1.5;
        let size = Role::MonoSm.metrics().0;
        let line = ui::code_layout::line_height(size);
        let height = side.rows.len().min(seen) as f32 * line + SP2 * 2.0;
        let lines = side.rows.iter().map(drawn).collect();
        container(ui::diff::inline(look, dark, size, lines, None, None))
            .height(Length::Fixed(height))
            .into()
    };
    column![ui::t(look, Role::Label, head), body]
        .spacing(SP2)
        .width(Length::Fill)
        .into()
}

fn actions<'a>(app: &App, look: &Look, found: &Found, from: u64, other: u64) -> Element<'a, Msg> {
    let pane = app.panes.iter().find(|p| p.snapshot.session.0 == from);
    let name = pane.map_or_else(String::new, |pane| other_name(app, pane, other));
    let hidden = app.clash.hidden(found);
    let waits = app.clash.waits(&found.key, other);
    let send = Msg::Clash;
    let mut buttons = row![].spacing(SP2);
    let told = if hidden {
        Some("No more warnings about this file today.".to_string())
    } else if waits {
        Some(format!(
            "{name} got one message: wait until this file is free, then read it again."
        ))
    } else {
        None
    };
    if told.is_some() {
        let again = ui::btn(look, Kind::Ghost, "Show the warning again");
        buttons = buttons.push(again.on_press(send(ClashMsg::ShowAgain)));
    } else {
        if !found.shared.is_empty() {
            let wait = ui::btn(look, Kind::Primary, format!("Ask {name} to wait"));
            buttons = buttons.push(wait.on_press(send(ClashMsg::Wait)));
        }
        let quiet = ui::btn(look, Kind::Ghost, "Don't warn about this file today");
        buttons = buttons.push(quiet.on_press(send(ClashMsg::Quiet)));
    }
    let close = ui::btn(look, Kind::Ghost, "Close").on_press(send(ClashMsg::Close));
    let mut body =
        column![row![buttons.wrap(), Space::new().width(Length::Fill), close].spacing(SP2)]
            .spacing(SP2);
    if let Some(words) = told {
        body = body.push(ui::tc(look, Role::Secondary, Ink::Text2, words));
    }
    if let Some(words) = app.clash.note.clone() {
        body = body.push(ui::tc(look, Role::Secondary, Ink::Needs, words));
    }
    body.into()
}

pub(super) fn layer<'a>(app: &App, p: Palette) -> Option<Element<'a, Msg>> {
    let (open, found) = app.clash.opened()?;
    let look = Look::new(p);
    let (mine, theirs) = found.from(open.from)?;
    let width = WIDTH.min(app.window.width - SP6 * 2.0);
    let stacked = width < STACKS_UNDER;
    let sides: Element<'a, Msg> = if stacked {
        column![
            side_column(app, &look, mine, STACKED_ROWS_SEEN),
            side_column(app, &look, theirs, STACKED_ROWS_SEEN)
        ]
        .spacing(SP3)
        .into()
    } else {
        row![
            side_column(app, &look, mine, ROWS_SEEN),
            side_column(app, &look, theirs, ROWS_SEEN)
        ]
        .spacing(SP3)
        .into()
    };
    let body = column![
        ui::t(&look, Role::SectionTitle, found.shown.clone()),
        ui::tc(&look, Role::Body, Ink::Text2, sentence(found)),
        sides,
        actions(app, &look, found, open.from, open.other),
    ]
    .spacing(SP4);
    Some(ui::dialog_layer_closing(
        &look,
        ui::dialog_card(&look, width, body),
        Msg::Clash(ClashMsg::Close),
    ))
}
