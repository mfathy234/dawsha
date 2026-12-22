//! The Files areas meet at exactly one line, with no strip of another colour beside it, as in 1.16.5.

use dawsha_desktop::app::{App, Layout as Screen, Msg};
use dawsha_desktop::files_ui::{OpenTab, TabBody};
use dawsha_desktop::settings::{Settings, Theme};
use dawsha_desktop::view::view;
use iced::advanced::layout::{Layout, Limits};
use iced::advanced::renderer::{Headless, Style};
use iced::advanced::widget::Tree;
use iced::{mouse, window, Color, Element, Pixels, Rectangle, Size};

const WIDTH: u32 = 1440;
const HEIGHT: u32 = 900;
type Pixel = [u8; 3];

fn picture(theme: Theme) -> Vec<u8> {
    let mut app = App::new(
        None,
        String::new(),
        Settings {
            theme,
            ..Settings::default()
        },
    );
    app.layout = Screen::Files;
    app.window = Size::new(WIDTH as f32, HEIGHT as f32);
    app.files.tabs.push(OpenTab {
        path: "src/totals.ts".into(),
        body: TabBody::Loading,
        line: None,
        column: None,
    });
    app.files.active = Some(0);
    let mut element: Element<'_, Msg> = view(&app, window::Id::unique());
    let mut renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        Default::default(),
        Pixels(13.0),
        Some("tiny-skia"),
    ))
    .expect("a software renderer");
    let mut tree = Tree::new(&element);
    let size = Size::new(WIDTH as f32, HEIGHT as f32);
    let node = element
        .as_widget_mut()
        .layout(&mut tree, &renderer, &Limits::new(Size::ZERO, size));
    element.as_widget().draw(
        &tree,
        &mut renderer,
        &iced::Theme::Dark,
        &Style {
            text_color: Color::WHITE,
        },
        Layout::new(&node),
        mouse::Cursor::Unavailable,
        &Rectangle::with_size(size),
    );
    renderer.screenshot(Size::new(WIDTH, HEIGHT), 1.0, Color::BLACK)
}

fn at(pixels: &[u8], x: u32, y: u32) -> Pixel {
    let start = ((y * WIDTH + x) * 4) as usize;
    [pixels[start], pixels[start + 1], pixels[start + 2]]
}

/// The runs of one colour along a line: colour and length.
fn runs(line: impl Iterator<Item = Pixel>) -> Vec<(Pixel, usize)> {
    line.fold(Vec::new(), |mut runs, pixel| {
        match runs.last_mut() {
            Some((last, length)) if *last == pixel => *length += 1,
            _ => runs.push((pixel, 1)),
        }
        runs
    })
}

#[test]
fn columns_meet_at_one_line() {
    for theme in [Theme::DawshaCards, Theme::DawshaDaylight] {
        let pixels = picture(theme);
        // A row of pixels without words: below the file list, above the lower sections.
        let row = runs((0..WIDTH).map(|x| at(&pixels, x, 600)));
        let widths: Vec<usize> = row.iter().map(|(_, length)| *length).collect();
        assert_eq!(
            row.len(),
            7,
            "rail, explorer, editor and inspector with three seams: {widths:?}"
        );
        assert_eq!([widths[1], widths[3], widths[5]], [1, 1, 1], "{widths:?}");
        assert_eq!(row[0].0, row[2].0, "rail and explorer share one colour");
        assert_eq!(
            row[2].0, row[6].0,
            "explorer and inspector share one colour"
        );
    }
}

#[test]
fn nothing_is_drawn_behind_the_logo() {
    for theme in [Theme::DawshaCards, Theme::DawshaDaylight] {
        let pixels = picture(theme);
        let bar = at(&pixels, 2, 2);
        // The rows just above the mark, where a tile behind it would show its edge.
        let stray = (4..14)
            .flat_map(|y| (12..50).map(move |x| (x, y)))
            .filter(|(x, y)| at(&pixels, *x, *y) != bar)
            .count();
        assert_eq!(stray, 0, "pixels around the logo");
    }
}

#[test]
fn bars_are_divided_by_lines() {
    for theme in [Theme::DawshaCards, Theme::DawshaDaylight] {
        let pixels = picture(theme);
        // A column of pixels right of the tabs and left of the path bar's buttons.
        let column = runs((49..HEIGHT).map(|y| at(&pixels, 900, y)));
        let lines = column.iter().filter(|(_, length)| *length == 1).count();
        assert_eq!(
            lines, 5,
            "under the run bar, the tabs and the path bar, over the panel tabs and the status bar: {:?}",
            column.iter().map(|(_, length)| *length).collect::<Vec<_>>()
        );
    }
}
