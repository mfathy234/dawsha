//! The path of the open file, shortened from the left so the file's name stays readable.

use crate::app::Msg;
use crate::ui::{self, Ink, Look, Role};
use iced::widget::{container, responsive, row};
use iced::{Element, Length};

const MARK: f32 = 12.0;
const BETWEEN: f32 = MARK + 2.0 * ui::tokens::SP2;
const CUT: &str = "\u{2026}";

pub(super) fn crumbs<'a>(look: Look, path: String, symbol: Option<String>) -> Element<'a, Msg> {
    responsive(move |size| {
        let mut parts: Vec<&str> = path.split('/').collect();
        let name = parts.pop().unwrap_or_default();
        let wide = |text: &str, role: Role| ui::text_width(text, role, None);
        let cut_room = wide(CUT, Role::Secondary) + BETWEEN;
        let needs = |dropped: usize, symbol: Option<&str>| {
            let folders: f32 = parts[dropped..]
                .iter()
                .map(|part| wide(part, Role::Secondary) + BETWEEN)
                .sum();
            let tail = symbol.map_or(0.0, |held| wide(held, Role::Label) + BETWEEN);
            let lead = if dropped > 0 { cut_room } else { 0.0 };
            lead + folders + wide(name, Role::Secondary) + tail
        };
        let dropped = (0..parts.len())
            .find(|&dropped| needs(dropped, symbol.as_deref()) <= size.width)
            .unwrap_or(parts.len());
        let symbol = symbol
            .as_deref()
            .filter(|held| needs(dropped, Some(*held)) <= size.width);
        let lead = if dropped > 0 { cut_room } else { 0.0 };
        let name = if needs(dropped, symbol) > size.width {
            ui::fit_width(name, size.width - lead, Role::Secondary, None)
        } else {
            name.to_string()
        };

        let mut line = row![]
            .spacing(ui::tokens::SP2)
            .align_y(iced::Alignment::Center);
        let words = |text: String, role: Role| {
            ui::t(&look, role, format!("\u{200E}{text}"))
                .wrapping(iced::widget::text::Wrapping::None)
        };
        let mark = || ui::icon_ink(&look, ui::icons::CHEVRON_RIGHT, MARK, Ink::Text3);
        if dropped > 0 {
            line = line
                .push(words(CUT.to_string(), Role::Secondary))
                .push(mark());
        }
        for part in &parts[dropped..] {
            line = line
                .push(words((*part).to_string(), Role::Secondary))
                .push(mark());
        }
        line = line.push(words(name, Role::Secondary));
        if let Some(symbol) = symbol {
            line = line
                .push(mark())
                .push(words(symbol.to_string(), Role::Label));
        }
        container(line).center_y(Length::Fill).clip(true).into()
    })
    .into()
}
