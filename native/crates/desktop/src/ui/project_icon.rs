//! Draws a project image whose path was resolved and confined by a background task.

use iced::widget::{container, image, svg};
use iced::{Element, Length};
use std::path::Path;

/// Draws a raster or SVG project icon at the requested square size.
pub fn project_icon<'a, M: 'a>(path: &str, size: f32) -> Element<'a, M> {
    project_icon_faded(path, size, 1.0)
}

/// [`project_icon`] at `opacity`, for a project with nothing running.
pub fn project_icon_faded<'a, M: 'a>(path: &str, size: f32, opacity: f32) -> Element<'a, M> {
    let widget: Element<'a, M> = if Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"))
    {
        svg(svg::Handle::from_path(path))
            .opacity(opacity)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        image(image::Handle::from_path(path))
            .opacity(opacity)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    };
    container(widget)
        .center_x(Length::Fixed(size))
        .center_y(Length::Fixed(size))
        .into()
}
