//! The SQL editor with line numbers, and the one-line box that edits a grid cell.

use super::look::{alpha, Look};
use super::sql_highlight::{self, SqlHighlighter};
use super::tokens::*;
use super::typo::{tc, Role};
use super::Ink;
use iced::keyboard::{key::Named, Key};
use iced::widget::text_editor::{Action, Binding, Content, KeyPress, Status};
use iced::widget::{container, row, scrollable, text_editor, Id};
use iced::{Background, Border, Element, Length, Padding};

const LINE: f32 = 20.0;
const PAD: f32 = 8.0;

fn focused(press: &KeyPress) -> bool {
    matches!(press.status, Status::Focused { .. })
}

/// What a cell box sends for its keys.
#[derive(Debug, Clone)]
pub struct CellKeys<M> {
    /// Enter.
    pub commit: M,
    /// Escape.
    pub cancel: M,
    /// Tab.
    pub next: M,
    /// Shift+Tab.
    pub previous: M,
    /// Ctrl+S.
    pub save: M,
    /// Ctrl+0.
    pub null: M,
}

/// The box that edits one cell in place.
pub fn cell_editor<'a, M: Clone + 'a>(
    look: &Look,
    content: &'a Content,
    id: Id,
    width: f32,
    invalid: bool,
    on_action: impl Fn(Action) -> M + 'a,
    keys: CellKeys<M>,
) -> Element<'a, M> {
    let look = *look;
    let (size, line_px, font) = Role::Secondary.metrics();
    text_editor(content)
        .id(id)
        .on_action(on_action)
        .font(font)
        .size(size)
        .line_height(iced::widget::text::LineHeight::Absolute(line_px.into()))
        .wrapping(iced::widget::text::Wrapping::None)
        .height(Length::Fixed(super::grid::GRID_ROW))
        .width(width)
        .padding(Padding::from([
            (super::grid::GRID_ROW - line_px) / 2.0,
            9.0,
        ]))
        .key_binding(move |press| {
            if !focused(&press) {
                return crate::input::text_key(content, press);
            }
            let message = match press.key.as_ref() {
                Key::Named(Named::Enter) => Some(&keys.commit),
                Key::Named(Named::Escape) => Some(&keys.cancel),
                Key::Named(Named::Tab) if press.modifiers.shift() => Some(&keys.previous),
                Key::Named(Named::Tab) => Some(&keys.next),
                Key::Character("s") if press.modifiers.command() => Some(&keys.save),
                Key::Character("0") if press.modifiers.command() => Some(&keys.null),
                _ => None,
            };
            match message {
                Some(message) => Some(Binding::Custom(message.clone())),
                None => crate::input::text_key(content, press),
            }
        })
        .style(move |_, _| text_editor::Style {
            background: Background::Color(look.p.well),
            border: Border {
                color: if invalid { look.p.err } else { look.p.accent },
                width: 1.5,
                radius: R_BADGE.into(),
            },
            placeholder: look.p.text3,
            value: look.p.text,
            selection: alpha(look.p.accent, 35.0),
        })
        .into()
}

/// How a SQL editor is placed: its widget ids, its height and how far it is scrolled.
pub struct SqlView {
    /// The text box.
    pub id: Id,
    /// The scrollable around the box and its line numbers.
    pub scroll: Id,
    /// The editor's height in pixels.
    pub height: f32,
    /// How far down it is scrolled.
    pub offset: f32,
}

/// The first and past-the-last lines an editor scrolled to `offset` shows, with a few spare.
fn shown_lines(offset: f32, height: f32) -> (usize, usize) {
    let lines = |pixels: f32| {
        let mut count = 0_usize;
        let mut left = pixels.clamp(0.0, 4_000_000.0);
        while left >= LINE * 1024.0 {
            left -= LINE * 1024.0;
            count += 1024;
        }
        while left >= LINE {
            left -= LINE;
            count += 1;
        }
        count
    };
    (lines(offset).saturating_sub(3), lines(offset + height) + 4)
}

/// A SQL editor with a column of line numbers; Ctrl+Enter sends `on_run`.
pub fn sql_editor<'a, M: Clone + 'a>(
    look: &Look,
    content: &'a Content,
    view: SqlView,
    on_action: impl Fn(Action) -> M + 'a,
    on_scroll: impl Fn(f32) -> M + 'a,
    on_run: M,
) -> Element<'a, M> {
    let look = *look;
    let SqlView {
        id,
        scroll,
        height,
        offset,
    } = view;
    let colours = sql_highlight::palette(&look);
    let (first, end) = shown_lines(offset, height);
    let settings = sql_highlight::Settings {
        first,
        end,
        colours,
    };
    let (size, _, font) = Role::Mono.metrics();
    let lines = content.line_count().max(1);
    let numbers = (1..=lines)
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    let editor = text_editor(content)
        .id(id)
        .placeholder("SELECT ...")
        .on_action(on_action)
        .font(font)
        .size(size)
        .line_height(iced::widget::text::LineHeight::Absolute(LINE.into()))
        .wrapping(iced::widget::text::Wrapping::None)
        .min_height((height - 2.0 - PAD * 2.0).max(LINE))
        .padding(Padding::from([PAD, SP2]))
        .key_binding(move |press| {
            let run = focused(&press)
                && press.modifiers.command()
                && matches!(press.key.as_ref(), Key::Named(Named::Enter));
            if run {
                Some(Binding::Custom(on_run.clone()))
            } else {
                crate::input::text_key(content, press)
            }
        })
        .style(move |_, _| text_editor::Style {
            background: Background::Color(iced::Color::TRANSPARENT),
            border: Border::default(),
            placeholder: alpha(look.p.text, 50.0),
            value: look.p.text,
            selection: colours.selection,
        })
        .highlight_with::<SqlHighlighter>(settings, sql_highlight::format);
    let gutter = container(
        tc(&look, Role::Mono, Ink::Text3, numbers)
            .color(look.p.text3)
            .align_x(iced::alignment::Horizontal::Right),
    )
    .width(Length::Fixed(40.0))
    .align_x(iced::alignment::Horizontal::Right)
    .padding(Padding {
        top: PAD,
        bottom: PAD,
        left: 0.0,
        right: SP2,
    });
    container(
        scrollable(row![gutter, editor])
            .id(scroll)
            .on_scroll(move |at| on_scroll(at.absolute_offset().y))
            .height(Length::Fill)
            .style(move |theme, status| super::layout::scroll_style(&look, theme, status)),
    )
    .height(Length::Fixed(height))
    .width(Length::Fill)
    .padding(1)
    .style(move |_| container::Style {
        // The theme's own well, as the grids and fields have, not a fixed editor colour.
        background: Some(Background::Color(look.p.well)),
        border: Border {
            color: look.line_strong,
            width: 1.0,
            radius: R_CONTROL.into(),
        },
        ..container::Style::default()
    })
    .into()
}
