//! The Mini window: every session with its status chip, and Pip's face. Clicking a row opens that
//! session in the main window.

use crate::app::{App, Msg};
use crate::mini::{self, Pill, Row};
use crate::settings::Theme;
use crate::theme::palette;
use crate::ui::{self, Ink, Lead, Look, Role, Tone};
use iced::widget::{column, row, Column};
use iced::{Element, Length};

use super::companion::{pip, pip_for};
use super::home_marks::agent_mark;

/// Pip's size in the Mini window's header, in pixels.
const PIP_SIZE: f32 = 36.0;

/// The Mini window's contents.
pub(super) fn mini_window(app: &App) -> Element<'_, Msg> {
    let p = palette(app.settings.theme, app.settings.accent);
    let look = Look::new(p);
    let rows = mini::rows(&app.panes);
    let summary = mini::summary(&rows);
    let mut list: Column<'static, Msg> = Column::new().spacing(2);
    if rows.is_empty() {
        list = list.push(ui::empty_line(&look, "No sessions running"));
    }
    for row in rows {
        list = list.push(session_row(&look, row, app.settings.theme));
    }
    let mut header = row![column![
        ui::t(&look, Role::SectionTitle, "Dawsha"),
        ui::tc(&look, Role::Caption, Ink::Text3, summary)
    ]
    .width(Length::Fill)]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    if app.settings.companion {
        header = header.push(pip(pip_for(app, std::time::Instant::now()), PIP_SIZE));
    }
    ui::region(
        p.chrome,
        column![header, ui::scroll(&look, list)].spacing(ui::tokens::SP3),
    )
    .padding(ui::tokens::SP3)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn session_row(look: &Look, session: Row, theme: Theme) -> Element<'static, Msg> {
    let tone = match session.pill {
        Pill::NeedsYou => Tone::Needs,
        Pill::Working => Tone::Accent,
        Pill::Idle | Pill::Ended => Tone::Muted,
    };
    ui::list_row(look, session.title.clone())
        .light()
        .lead(Lead::Element(agent_mark(look, session.kind, theme)))
        .trailing(ui::chip(look, tone, session.pill.label()).size(ui::ChipSize::Sm))
        .on_press(Msg::MiniFocus(session.pane))
        .into()
}
