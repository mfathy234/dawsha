//! The query editor's divider is dragged up and down, not sideways.
use dawsha_desktop::ui::{self, Look};
use iced::advanced::renderer::Headless;
use iced::advanced::{clipboard, mouse};
use iced::{Event, Pixels, Point, Size};
use iced_runtime::user_interface::{Cache, UserInterface};

fn drag(from: Point, to: Point) -> Vec<f32> {
    let mut renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        ui::fonts::ui(),
        Pixels(13.0),
        Some("tiny-skia"),
    ))
    .expect("renderer");
    let app = dawsha_desktop::app::App::new(None, String::new(), Default::default());
    let look = Look::new(dawsha_desktop::theme::palette(
        app.settings.theme,
        app.settings.accent,
    ));
    let mut view = UserInterface::build(
        ui::height_grip(&look, 200.0, |height| height),
        Size::new(400.0, 8.0),
        Cache::new(),
        &mut renderer,
    );
    let mut heights = Vec::new();
    for (at, event) in [
        (from, mouse::Event::ButtonPressed(mouse::Button::Left)),
        (to, mouse::Event::CursorMoved { position: to }),
        (to, mouse::Event::ButtonReleased(mouse::Button::Left)),
    ] {
        view.update(
            &[Event::Mouse(event)],
            mouse::Cursor::Available(at),
            &mut renderer,
            &mut clipboard::Null,
            &mut heights,
        );
    }
    heights
}

#[test]
fn the_divider_follows_the_pointer_down_and_ignores_sideways_moves() {
    assert_eq!(
        drag(Point::new(200.0, 4.0), Point::new(200.0, 54.0)),
        [250.0]
    );
    assert_eq!(drag(Point::new(10.0, 4.0), Point::new(390.0, 4.0)), [200.0]);
}
