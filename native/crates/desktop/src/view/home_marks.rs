//! The agent mark used on Home rows, built on the design system.

use crate::pane::Kind;
use crate::settings::Theme;
use crate::theme::mark;
use crate::ui::{self, icons, Look};
use iced::Element;

/// The agent's lettered mark, or a terminal icon for a shell.
pub(super) fn agent_mark<'a, M: 'a>(look: &Look, kind: Kind, theme: Theme) -> Element<'a, M> {
    if kind == Kind::Shell {
        // As wide as a lettered mark, so names line up under each other in a list.
        return iced::widget::container(ui::icon_ink(
            look,
            icons::TERMINAL,
            ui::tokens::ICON_MD,
            ui::Ink::Text2,
        ))
        .center(iced::Length::Fixed(ui::tokens::ICON_XL))
        .into();
    }
    let (letter, bg, fg) = mark(kind, theme);
    ui::mark(look, letter, bg, fg, ui::tokens::ICON_XL)
}
