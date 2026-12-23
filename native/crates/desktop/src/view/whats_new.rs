//! The "What's new" dialog: this version's notes, and the older ones on request.

use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role};
use iced::widget::{column, container, scrollable};
use iced::{Element, Length};

/// How tall the notes may grow before they scroll.
const NOTES_HEIGHT: f32 = 360.0;

pub(super) fn dialog(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let older = app.whats_new?;
    let look = Look::new(p);
    let version = crate::app_info::app_info().version;
    let entries = crate::whats_new::entries_up_to(version);
    let from = app.whats_new_from.as_deref();
    let fresh = from.map_or(1, |seen| {
        entries
            .iter()
            .take_while(|entry| crate::update_check::is_newer(&entry.version, seen))
            .count()
            .max(1)
    });
    let count = if older { entries.len() } else { fresh };
    let mut notes = column![].spacing(ui::tokens::SP2);
    if let Some(seen) = from {
        notes = notes.push(ui::tc(
            &look,
            Role::Secondary,
            Ink::Text3,
            format!("Updated from {seen}"),
        ));
    }
    if entries.is_empty() {
        notes = notes.push(ui::t(
            &look,
            Role::Body,
            "No release notes for this version.",
        ));
    }
    for entry in entries.iter().take(count) {
        notes = notes.push(ui::t(
            &look,
            Role::CardTitle,
            format!("{}  ·  {}", entry.version, entry.date),
        ));
        for (heading, points) in &entry.sections {
            notes = notes.push(ui::tc(&look, Role::Label, Ink::Text2, heading.clone()));
            for point in points {
                notes = notes.push(ui::t(&look, Role::Secondary, format!("• {point}")));
            }
        }
    }
    let lines = scrollable(
        container(notes)
            .width(Length::Fill)
            .padding(iced::Padding::ZERO.right(ui::tokens::SP4)),
    );
    let body = container(ui::layout::themed(&look, lines)).max_height(NOTES_HEIGHT);
    let mut actions: Vec<Element<'_, Msg>> = Vec::new();
    if !older && entries.len() > fresh {
        actions.push(
            ui::btn(&look, Kind::Ghost, "Show older versions")
                .on_press(Msg::WhatsNew(Some(true)))
                .into(),
        );
    }
    actions.push(
        ui::btn(&look, Kind::Primary, "Got it")
            .on_press(Msg::WhatsNew(None))
            .into(),
    );
    let frame = ui::dialog_frame(
        &look,
        format!("What's new in Dawsha {version}"),
        body.into(),
        actions,
    );
    Some(ui::dialog_layer(&look, frame))
}
