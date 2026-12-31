//! What lies over a terminal for its tools: images, the bars of a scrolled view, the selection bar, the block
//! menu and the panels.

use super::term_panels::{outline, reading, summary};
use crate::app::files::term_paths::PathAct;
use crate::app::term_tools::{self as tools, TermMsg};
use crate::app::{App, Msg};
use crate::pane::Pane;
use crate::term_blocks::{self, BlockKind, Status};
use crate::term_state::{Cache, Open};
use crate::theme::{Palette, PANE_PAD};
use crate::ui::{self, Ink, Lead, Look, Role};
use iced::widget::{container, row, stack, Column, Row, Space};
use iced::{Element, Length, Padding, Rectangle};

const MOST_TICKS: usize = 250;
const MENU_WIDTH: f32 = 240.0;

pub(super) fn msg(message: TermMsg) -> Msg {
    Msg::Term(message)
}

/// `content` with its top left corner at `x`, `y`.
fn at<'a>(x: f32, y: f32, content: impl Into<Element<'a, Msg>>) -> Element<'a, Msg> {
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top: y.max(0.0),
            left: x.max(0.0),
            right: 0.0,
            bottom: 0.0,
        })
        .into()
}

pub(super) fn small<'a>(look: &Look, label: &'a str, message: TermMsg) -> Element<'a, Msg> {
    ui::btn(look, ui::Kind::Ghost, label)
        .size(ui::Size::Sm)
        .on_press(msg(message))
        .into()
}

pub(super) fn text<'a>(look: &Look, role: Role, ink: Ink, content: String) -> Element<'a, Msg> {
    ui::line(look, role, ink, content).into()
}

pub(super) fn over<'a>(
    app: &'a App,
    pane: &'a Pane,
    i: usize,
    p: Palette,
    body: Element<'a, Msg>,
) -> Element<'a, Msg> {
    let look = Look::new(p);
    let session = pane.snapshot.session;
    let cache = app.term.cache.get(&session);
    let mut layers = stack![body];
    if let Some(images) = images(app, pane, crate::app::rows_window(app, i).0) {
        layers = layers.push(images);
    }
    if let Some(cache) = cache {
        if let Some((_, from, to)) = app.term.flash.filter(|(s, _, _)| *s == session) {
            let top = cache.top(pane.offset);
            let rows = usize::from(pane.snapshot.rows);
            if to >= top && from < top + rows {
                let first = from.saturating_sub(top);
                let height = ((to - top).min(rows - 1) + 1 - first) as f32 * app.pane_cell(pane).1;
                let y = PANE_PAD + first as f32 * app.pane_cell(pane).1;
                layers = layers.push(at(0.0, y, ui::term_flash(&look, height)));
            }
        }
        if pane.offset > 0 {
            for layer in bars(app, pane, i, cache, &look) {
                layers = layers.push(layer);
            }
        }
        if let Some(time) = line_time(app, pane, i, cache, &look) {
            layers = layers.push(time);
        }
    }
    let open = app.term.open.as_ref().filter(|(s, _)| *s == session);
    match open.map(|(_, open)| open) {
        None => {
            if let Some(bar) = selection_bar(app, pane, i, &look) {
                layers = layers.push(bar);
            }
        }
        Some(Open::Menu { at: point, block }) => {
            layers = layers.push(menu(app, pane, *point, *block, &look));
        }
        Some(Open::Path {
            at: point,
            folder,
            file,
        }) => {
            layers = layers.push(path_menu(app, pane, *point, (folder, file), &look));
        }
        Some(Open::Reading { unfolded }) => {
            if let Some(cache) = cache {
                layers = layers.push(reading(app, pane, cache, unfolded, &look));
            }
        }
        Some(Open::Outline { query, index }) => {
            layers = layers.push(outline(app, pane, cache, query, *index, &look));
        }
        Some(Open::Pick { label, .. }) => {
            let mut items = vec![ui::menu_group(&look, *label)];
            for (id, name) in tools::receivers(app, session) {
                items.push(ui::menu_item(
                    &look,
                    Lead::None,
                    name,
                    None,
                    false,
                    Some(msg(TermMsg::Choose(id))),
                ));
            }
            let pop = ui::menu(&look, MENU_WIDTH, items);
            layers = layers.push(at(
                PANE_PAD,
                PANE_PAD,
                crate::ui::focus::layer(iced::widget::opaque(pop)),
            ));
        }
        Some(Open::Summary { state, shown }) => {
            layers = layers.push(summary(pane, state, *shown, &look));
        }
    }
    if let Some(bar) = super::term_find_bar::bar(app, pane, &look) {
        layers = layers.push(bar);
    }
    layers.into()
}

/// The choices of a file path under the pointer.
fn path_menu<'a>(
    app: &App,
    pane: &Pane,
    point: iced::Point,
    (folder, file): (&str, &crate::file_links::FileRef),
    look: &Look,
) -> Element<'a, Msg> {
    let item = |label: &'a str, hint: Option<&'a str>, act: PathAct| {
        let chosen = TermMsg::Path(folder.to_string(), file.clone(), act);
        ui::menu_item(
            look,
            Lead::None,
            label,
            hint.map(Into::into),
            false,
            Some(msg(chosen)),
        )
    };
    let outside = crate::app::files::term_paths::is_outside(file);
    let items = if outside {
        vec![
            item("Open", Some("Ctrl+click"), PathAct::Open),
            item(
                crate::system_words::on("Show in Explorer", "Show in Finder"),
                None,
                PathAct::Reveal,
            ),
            item("Open in VS Code", None, PathAct::Code),
            ui::menu_separator(look),
            item("Copy path", None, PathAct::Copy),
        ]
    } else {
        vec![
            item("Open in Files", None, PathAct::Files),
            item(
                "Open in Files, new tab",
                Some("Ctrl+click"),
                PathAct::NewTab,
            ),
            item("Open in VS Code", None, PathAct::Code),
            ui::menu_separator(look),
            item("Copy path", None, PathAct::Copy),
            item("Copy relative path", None, PathAct::CopyRelative),
        ]
    };
    let height = items.len() as f32 * 30.0 + 8.0;
    let room = f32::from(pane.snapshot.rows) * app.pane_cell(pane).1;
    let x = point
        .x
        .min(f32::from(pane.snapshot.cols) * app.pane_cell(pane).0 - MENU_WIDTH);
    let y = point.y.min(room - height);
    at(
        x,
        y,
        crate::ui::focus::layer(iced::widget::opaque(ui::menu(look, MENU_WIDTH, items))),
    )
}

/// The images whose cells are on screen, each cut to those cells.
fn images<'a>(app: &App, pane: &Pane, skip: usize) -> Option<Element<'a, Msg>> {
    let kept = app.term.pictures.get(&pane.snapshot.session)?;
    let (w, h) = app.pane_cell(pane);
    let pieces: Vec<_> = pane
        .images
        .iter()
        .filter_map(|run| {
            let mut parts = run
                .url
                .strip_prefix(dawsha_terminal::screen::IMAGE_SCHEME)?
                .split(':');
            let picture = kept.get(parts.next()?.parse().ok()?)?;
            let row: u16 = parts.next()?.parse().ok()?;
            let col: u16 = parts.next()?.parse().ok()?;
            let y = PANE_PAD + (f32::from(run.row) - skip as f32) * h;
            Some(ui::ImagePiece {
                handle: picture.handle.clone(),
                image: Rectangle {
                    x: PANE_PAD + f32::from(col) * w,
                    y: y - f32::from(row) * h,
                    width: picture.width as f32,
                    height: picture.height as f32,
                },
                cells: Rectangle {
                    x: PANE_PAD + f32::from(run.col) * w,
                    y,
                    width: f32::from(run.len) * w,
                    height: h,
                },
            })
        })
        .collect();
    (!pieces.is_empty()).then(|| ui::term_images(pieces))
}

/// The prompt being answered, the long block the view is inside, its gutter line and the ticks.
fn bars<'a>(
    app: &App,
    pane: &Pane,
    i: usize,
    cache: &'a Cache,
    look: &Look,
) -> Vec<Element<'a, Msg>> {
    let (skip, rows) = crate::app::rows_window(app, i);
    let top = cache.top(pane.offset) + skip;
    let h = app.pane_cell(pane).1;
    let blocks = &cache.blocks;
    let mut out = Vec::new();
    let mut strips = Column::new();
    let prompt = blocks
        .iter()
        .take_while(|b| b.start < top)
        .filter(|b| b.kind == BlockKind::Prompt)
        .last();
    if let Some(prompt) = prompt {
        let words = text(
            look,
            Role::Secondary,
            Ink::Text2,
            format!("› {}", prompt.title),
        );
        let jump = msg(TermMsg::ShowRow(prompt.start, prompt.end));
        let press = ui::content_button(look, ui::Kind::Ghost, words, jump);
        strips = strips.push(ui::term_strip(look, press));
    }
    let inside = term_blocks::at_row(blocks, top).map(|i| &blocks[i]);
    if let Some(block) = inside.filter(|b| top <= b.end && b.end - b.start + 1 > rows) {
        let line = format!(
            "line {} of {}",
            top - block.start + 1,
            block.end - block.start + 1
        );
        let end = block.end.saturating_sub(rows.saturating_sub(2));
        let content = row![
            container(text(look, Role::Secondary, Ink::Text, block.title.clone()))
                .width(Length::Fill)
                .clip(true),
            text(look, Role::Secondary, Ink::Text3, line),
            small(look, "↑ Start", TermMsg::ShowRow(block.start, block.end)),
            small(look, "Skip to end ↓", TermMsg::ShowRow(end, block.end)),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
        strips = strips.push(ui::term_strip(look, content));
    }
    out.push(strips.into());
    let middle = term_blocks::at_row(blocks, top + rows / 2).map(|i| &blocks[i]);
    if let Some(block) =
        middle.filter(|b| b.kind != BlockKind::Prompt && top <= b.end && b.end - b.start + 1 >= 4)
    {
        let from = block.start.saturating_sub(top);
        let to = (block.end + 1 - top).min(rows);
        let mark = ui::term_mark(look, Ink::Text3, 2.0, to.saturating_sub(from) as f32 * h);
        out.push(at(4.0, PANE_PAD + from as f32 * h, mark));
    }
    out.push(ticks(app, pane, i, cache, look));
    out
}

/// One tick per slot of the pane's right edge; errors and questions win over commands.
fn ticks<'a>(app: &App, pane: &Pane, i: usize, cache: &Cache, look: &Look) -> Element<'a, Msg> {
    let height = crate::app::rows_window(app, i).1 as f32 * app.pane_cell(pane).1;
    let length = cache.rows.len().max(1);
    let mut slots = std::collections::BTreeMap::new();
    for block in &cache.blocks {
        let (rank, ink) = match block.kind {
            BlockKind::Prompt => (1, Ink::Accent),
            BlockKind::Question => (3, Ink::Needs),
            BlockKind::Tool | BlockKind::Command => (0, Ink::Text3),
            BlockKind::Reply => continue,
        };
        let failed = block
            .errors
            .first()
            .map(|(row, _)| (*row, (2, Ink::Danger)));
        for (row, (rank, ink)) in std::iter::once((block.start, (rank, ink))).chain(failed) {
            let slot = row * MOST_TICKS / length;
            if slots.get(&slot).is_none_or(|(held, _, _)| rank > *held) {
                slots.insert(slot, (rank, ink, row));
            }
        }
    }
    let mut layers = iced::widget::Stack::new()
        .width(Length::Fill)
        .height(Length::Fill);
    for (_, ink, row) in slots.into_values() {
        let y = PANE_PAD + row as f32 / length as f32 * height;
        let press = ui::content_button(
            look,
            ui::Kind::Ghost,
            ui::term_mark(look, ink, 6.0, 2.0),
            msg(TermMsg::ShowRow(row.saturating_sub(2), row)),
        );
        layers = layers.push(
            container(press)
                .width(Length::Fill)
                .padding(Padding::ZERO.top(y))
                .align_x(iced::alignment::Horizontal::Right),
        );
    }
    layers.into()
}

/// When the row under the pointer at the left edge was written.
fn line_time<'a>(
    app: &App,
    pane: &Pane,
    i: usize,
    cache: &Cache,
    look: &Look,
) -> Option<Element<'a, Msg>> {
    let (_, cell) = app.hovered_cell().filter(|(index, _)| *index == i)?;
    let (w, h) = app.pane_cell(pane);
    if app.term.pointer.get().x > PANE_PAD + w {
        return None;
    }
    let stamp = cache.rows.get(cache.top(pane.offset) + cell.row)?.at;
    if stamp == 0 {
        return None;
    }
    let now = u64::try_from(crate::services::now_millis()).unwrap_or_default();
    let words = text(
        look,
        Role::Secondary,
        Ink::Text2,
        term_blocks::line_time(stamp, now),
    );
    let pop = ui::term_pop(look, container(words).padding(Padding::from([0.0, 6.0])));
    let row = cell.row.saturating_sub(crate::app::rows_window(app, i).0);
    Some(at(14.0, PANE_PAD + row as f32 * h, pop))
}

fn selection_bar<'a>(app: &App, pane: &Pane, i: usize, look: &Look) -> Option<Element<'a, Msg>> {
    if app.dragging || i != app.focused {
        return None;
    }
    let selected = tools::selected_text(app)?;
    if selected.trim().chars().count() < 2 {
        return None;
    }
    let (_, end) = pane.selection?.ordered();
    let mut buttons = Row::new()
        .spacing(2)
        .push(small(look, "Ask another session", TermMsg::Ask));
    if crate::file_links::first_ref(&selected).is_some() {
        buttons = buttons.push(small(look, "Open file", TermMsg::OpenFile));
    }
    buttons = buttons
        .push(small(look, "Search in Files", TermMsg::SearchFiles))
        .push(small(look, "Copy", TermMsg::Copy));
    let h = app.pane_cell(pane).1;
    let (skip, rows) = crate::app::rows_window(app, i);
    let below = (end.row + 1).saturating_sub(skip);
    // Under the selection; above it when there is no room.
    let y = if below + 2 <= rows {
        PANE_PAD + below as f32 * h + 4.0
    } else {
        let (start, _) = pane.selection?.ordered();
        PANE_PAD + start.row.saturating_sub(skip) as f32 * h - 36.0
    };
    Some(at(PANE_PAD, y, ui::term_pop(look, buttons)))
}

fn menu<'a>(
    app: &App,
    pane: &Pane,
    point: iced::Point,
    block: Option<usize>,
    look: &Look,
) -> Element<'a, Msg> {
    let item = |label: String, message: TermMsg| {
        ui::menu_item(look, Lead::None, label, None, false, Some(msg(message)))
    };
    let mut items: Vec<Element<'a, Msg>> = Vec::new();
    if tools::selected_text(app).is_some() {
        items.push(item("Copy".into(), TermMsg::Copy));
        items.push(item("Copy as Markdown".into(), TermMsg::CopyMarkdown));
        items.push(item("Copy as image".into(), TermMsg::CopyImage));
        items.push(item("Ask another session…".into(), TermMsg::Ask));
    }
    let found = block.filter(|&i| i < app.term.blocks(pane.snapshot.session).len());
    if let Some(index) = found {
        if !items.is_empty() {
            items.push(ui::menu_separator(look));
        }
        items.push(item("Select this block".into(), TermMsg::SelectBlock));
        items.push(item("Copy block as Markdown".into(), TermMsg::CopyBlock));
        if app.term.blocks(pane.snapshot.session)[index].status == Status::Failed {
            items.push(item(
                format!("Send failure to {}", pane.kind.label()),
                TermMsg::SendFailure(index),
            ));
        }
    }
    if items.is_empty() {
        return Space::new().into();
    }
    let height = items.len() as f32 * 30.0 + 8.0;
    let room = f32::from(pane.snapshot.rows) * app.pane_cell(pane).1;
    let x = point
        .x
        .min(f32::from(pane.snapshot.cols) * app.pane_cell(pane).0 - MENU_WIDTH);
    let y = point.y.min(room - height);
    at(
        x,
        y,
        crate::ui::focus::layer(iced::widget::opaque(ui::menu(look, MENU_WIDTH, items))),
    )
}
