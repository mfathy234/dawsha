//! The drawn result stays readable: the terminal text colour against the pixel the grid draws
//! behind it, over a white and over a black picture, in every theme. The scene is rendered with the
//! headless software renderer and the contrast is measured on the pixels it produced.

use dawsha_desktop::app::Msg;
use dawsha_desktop::background_image::DIM_DEFAULT;
use dawsha_desktop::settings::{Accent, Theme};
use dawsha_desktop::theme::{palette, GAP, PANE_PAD};
use dawsha_desktop::ui::{self, Look};
use iced::advanced::layout::{Layout, Limits};
use iced::advanced::mouse;
use iced::advanced::renderer::{Headless, Style};
use iced::advanced::widget::Tree;
use iced::widget::{container, image, stack, text};
use iced::{Color, Element, Length, Pixels, Rectangle, Size};

const PANE_WIDTH: f32 = 420.0;
const PANE_HEIGHT: f32 = 240.0;
const HEADER: f32 = 36.0;
const MIN_CONTRAST: f64 = 4.5;

fn picture(value: u8) -> image::Handle {
    image::Handle::from_rgba(8, 8, [value, value, value, 255].repeat(64))
}

fn scene(look: &Look, handle: &image::Handle, dim: u8) -> Element<'static, Msg> {
    let header: Element<'static, Msg> = container(text("")).height(HEADER).into();
    let body: Element<'static, Msg> = container(
        text("PS demo> cargo test -q")
            .color(look.p.term_fg)
            .size(14.0),
    )
    .padding(PANE_PAD)
    .height(Length::Fill)
    .into();
    let pane = ui::pane_frame(
        look,
        true,
        false,
        header,
        body,
        (PANE_WIDTH, PANE_HEIGHT),
        Some(dim),
    );
    stack![
        ui::backdrop(handle),
        container(pane)
            .padding(GAP)
            .width(Length::Fill)
            .height(Length::Fill)
    ]
    .into()
}

fn render(element: &mut Element<'_, Msg>, width: u32, height: u32) -> Vec<u8> {
    let mut renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        Default::default(),
        Pixels(13.0),
        Some("tiny-skia"),
    ))
    .expect("a software renderer");
    let mut tree = Tree::new(&*element);
    let limits = Limits::new(Size::ZERO, Size::new(width as f32, height as f32));
    let node = element
        .as_widget_mut()
        .layout(&mut tree, &renderer, &limits);
    let viewport = Rectangle::with_size(Size::new(width as f32, height as f32));
    element.as_widget().draw(
        &tree,
        &mut renderer,
        &iced::Theme::Dark,
        &Style {
            text_color: Color::WHITE,
        },
        Layout::new(&node),
        mouse::Cursor::Unavailable,
        &viewport,
    );
    renderer.screenshot(Size::new(width, height), 1.0, Color::BLACK)
}

fn luminance(color: [f64; 3]) -> f64 {
    let linear = |channel: f64| {
        if channel <= 0.039_28 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color[0]) + 0.7152 * linear(color[1]) + 0.0722 * linear(color[2])
}

fn contrast(a: [f64; 3], b: [f64; 3]) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

fn rgb(color: Color) -> [f64; 3] {
    [f64::from(color.r), f64::from(color.g), f64::from(color.b)]
}

/// The pixel inside the pane body, away from the text at the top-left.
fn body_pixel(pixels: &[u8], width: u32) -> [f64; 3] {
    let x = GAP as u32 + PANE_WIDTH as u32 - 24;
    let y = GAP as u32 + PANE_HEIGHT as u32 - 24;
    let at = ((y * width + x) * 4) as usize;
    [pixels[at], pixels[at + 1], pixels[at + 2]].map(|c| f64::from(c) / 255.0)
}

fn contrast_over(theme: Theme, value: u8) -> f64 {
    let p = palette(theme, Accent::Emerald);
    let look = Look::new(p);
    let width = PANE_WIDTH as u32 + 2 * GAP as u32;
    let height = PANE_HEIGHT as u32 + 2 * GAP as u32;
    let handle = picture(value);
    let mut element = scene(&look, &handle, DIM_DEFAULT);
    let pixels = render(&mut element, width, height);
    contrast(rgb(p.term_fg), body_pixel(&pixels, width))
}

#[test]
fn the_text_stays_readable_over_a_white_and_a_black_picture_in_every_theme() {
    let mut failures = Vec::new();
    for theme in Theme::ALL {
        for value in [255u8, 0u8] {
            let ratio = contrast_over(theme, value);
            if ratio < MIN_CONTRAST {
                failures.push(format!("{theme:?} over {value}: {ratio:.2}"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "under {MIN_CONTRAST}:\n{}",
        failures.join("\n")
    );
}
