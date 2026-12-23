//! Drawn pixels of the shared components: no edge where Electron 1.16.5 has none.

use dawsha_desktop::settings::{Accent, Theme};
use dawsha_desktop::theme::{palette, PANEL_WIDTH};
use dawsha_desktop::ui::{self, Look};
use iced::advanced::layout::Limits;
use iced::advanced::renderer::{Headless, Style};
use iced::advanced::widget::Tree;
use iced::advanced::{mouse, Layout};
use iced::widget::{row, Space};
use iced::{Color, Element, Length, Pixels, Point, Rectangle, Size};

struct Picture {
    width: u32,
    rgba: Vec<u8>,
    size: Size,
}

impl Picture {
    fn at(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * self.width + x) * 4) as usize;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2]]
    }
}

/// Loads the shipped typefaces, so a PC without them measures the same words.
fn load_fonts() {
    static LOADED: std::sync::Once = std::sync::Once::new();
    LOADED.call_once(|| {
        let mut system = iced::advanced::graphics::text::font_system()
            .write()
            .expect("font system locks");
        for file in ui::fonts::FILES {
            system.load_font(std::borrow::Cow::Borrowed(file));
        }
    });
}

fn draw(mut element: Element<'_, ()>, size: Size, ground: Color) -> Picture {
    load_fonts();
    let mut renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        Default::default(),
        Pixels(13.0),
        Some("tiny-skia"),
    ))
    .expect("software renderer");
    let mut tree = Tree::new(&element);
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
        &Rectangle::new(Point::ORIGIN, size),
    );
    let px = Size::new(size.width as u32, size.height as u32);
    Picture {
        width: px.width,
        rgba: renderer.screenshot(px, 1.0, ground),
        size: node.size(),
    }
}

fn look(theme: Theme) -> Look {
    Look::new(palette(theme, Accent::Emerald))
}

fn blank<'a>(width: f32, height: f32) -> Element<'a, ()> {
    Space::new()
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
        .into()
}

#[test]
fn a_card_inside_a_card_draws_no_edge_and_no_second_fill() {
    for theme in [Theme::GridDark, Theme::DawshaDaylight] {
        let look = look(theme);
        let inner = ui::card(&look, blank(100.0, 40.0));
        let picture = draw(
            ui::card(&look, inner).into(),
            Size::new(200.0, 120.0),
            look.p.bg,
        );
        let surface = picture.at(8, 36);
        for x in [16, 17, 40] {
            assert_eq!(picture.at(x, 36), surface, "inner edge at {x}");
        }
        assert_eq!(picture.at(40, 16), surface, "inner top edge");
        assert_ne!(picture.at(0, 36), surface, "the outer card keeps its edge");
    }
}

#[test]
fn a_card_beside_a_card_keeps_its_edge() {
    let look = look(Theme::GridDark);
    let pair = row![
        ui::card(&look, blank(40.0, 40.0)),
        ui::card(&look, blank(40.0, 40.0))
    ];
    let picture = draw(pair.into(), Size::new(160.0, 100.0), look.p.bg);
    assert_ne!(picture.at(72, 36), picture.at(80, 36));
}

#[test]
fn a_table_head_stays_inside_the_round_corner() {
    for theme in [Theme::GridDark, Theme::DawshaDaylight] {
        let look = look(theme);
        let head = row![
            ui::head_cell(&look, "a", Length::Fixed(80.0)),
            ui::head_cell(&look, "b", Length::Fixed(80.0))
        ];
        let table: Element<'_, ()> = ui::table_frame(&look, head);
        let picture = draw(table, Size::new(200.0, 60.0), look.p.bg);
        let outside = picture.at(199, 59);
        assert_eq!(picture.at(1, 1), outside, "top left corner");
        assert_eq!(picture.at(158, 1), outside, "top right corner");
    }
}

#[test]
fn the_side_panel_is_as_wide_as_the_room_kept_for_it_and_has_no_seam() {
    let look = look(Theme::GridDark);
    let panel = ui::side_panel(
        &look,
        blank(10.0, 10.0),
        blank(10.0, 10.0),
        blank(10.0, 10.0),
        None,
    );
    let picture = draw(panel, Size::new(600.0, 400.0), look.p.bg);
    assert_eq!(picture.size.width, PANEL_WIDTH);
    let ground = picture.at(599, 399);
    assert_eq!(
        picture.at(100, 2),
        ground,
        "the card stands clear of the top"
    );
    assert_eq!(picture.at(377, 200), ground, "and of the window's edge");
    assert_ne!(picture.at(100, 200), ground, "the card itself is drawn");
}

#[test]
fn every_side_panel_tab_fits_the_panel() {
    let look = look(Theme::GridDark);
    let words = ["Session", "Accounts", "Usage", "Skills", "Recordings"];
    let items = words
        .into_iter()
        .map(|label| ui::PanelTabItem {
            count: String::new(),
            icon: ui::icons::INFO,
            label,
            selected: false,
            on_press: (),
        })
        .collect();
    let room = PANEL_WIDTH - 14.0;
    let picture = draw(
        ui::panel_tabs(&look, items),
        Size::new(room, 60.0),
        look.p.bg,
    );
    assert_eq!(picture.size.width, room);
    let share = room / words.len() as f32;
    for label in words {
        let width = ui::text_width(label, ui::Role::Caption, None);
        assert!(width < share, "{label} is {width} wide in {share}");
    }
}
