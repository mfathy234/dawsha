//! A terminal pane's own text size: Ctrl+=, Ctrl+-, Ctrl+0 and Ctrl+wheel, kept with what is remembered of it.

use super::panes::resize_all;
use super::{care, App, Msg};
use iced::Task;

const SMALLEST: f32 = 10.0;
const LARGEST: f32 = 28.0;

/// One size up or down, or with 0 back to the size every terminal has.
pub(super) fn zoom(app: &mut App, i: usize, step: i8) -> Task<Msg> {
    let Some(pane) = app.panes.get(i) else {
        return Task::none();
    };
    let now = app.font_of(pane);
    let size = (now + f32::from(step)).round().clamp(SMALLEST, LARGEST) as u8;
    let session = pane.snapshot.session.0;
    care::change(app, session, |mine| {
        mine.zoom = (step != 0).then_some(size);
    });
    resize_all(app);
    Task::none()
}
