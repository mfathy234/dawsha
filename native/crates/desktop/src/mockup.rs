//! An approved mockup beside the built screen: finding the places that differ, and what is said about them.
//! Comparing reads whole pictures: call [`compare`] off the window's thread.

use crate::tried::Shot;
use iced::widget::image::Handle;
use image::{imageops, ImageFormat, RgbaImage};
use std::io::Cursor;

/// The most places one comparison names.
pub const PLACES_MAX: usize = 12;
/// The most characters of a place's name.
pub const NAME_MAX: usize = 80;
/// How far one colour channel may be off: antialiasing and small colour shifts.
const TOLERANCE: u8 = 28;
/// How far a pixel may have moved and still count as the same.
const SHIFT: u32 = 2;
/// Differing pixels are gathered in square cells of this size.
const CELL: u32 = 8;
/// A cell with fewer differing pixels is a speck.
const CELL_LEAST: u16 = 4;
/// Boxes closer than this are one place.
const NEAR: u32 = 16;
/// A box this small may be the corner of something whose roundness changed.
const CORNER_MOST: u32 = 40;
/// Pictures whose shapes differ more than this are said to.
const SHAPE_SLACK: f32 = 1.1;

/// A part of the built picture, in its pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Area {
    fn joined(self, other: Area) -> Area {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Area {
            x,
            y,
            w: (self.x + self.w).max(other.x + other.w) - x,
            h: (self.y + self.h).max(other.y + other.h) - y,
        }
    }

    fn near(self, other: Area, gap: u32) -> bool {
        self.x <= other.x + other.w + gap
            && other.x <= self.x + self.w + gap
            && self.y <= other.y + other.h + gap
            && other.y <= self.y + self.h + gap
    }
}

/// Whose words a place's name is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    Agent,
    Person,
}

#[derive(Debug, Clone)]
pub struct Place {
    pub area: Area,
    pub name: Option<(String, By)>,
    pub ticked: bool,
}

/// What comparing the two found.
#[derive(Debug, Clone)]
pub struct Compared {
    /// The built picture it was made for.
    pub built: iced::advanced::image::Id,
    /// The mockup at the built picture's size.
    pub mockup: Handle,
    pub width: u32,
    pub height: u32,
    pub places: Vec<Place>,
    pub shapes_differ: bool,
}

/// The mockup the person approved for one check.
#[derive(Debug, Clone)]
pub struct Mockup {
    pub shot: Shot,
    /// As it was named, to tell the agent.
    pub path: String,
    /// Unix milliseconds.
    pub at: i64,
    /// None while the places are looked for.
    pub compared: Option<Result<Compared, String>>,
    /// The names of what was last sent back.
    pub sent: Vec<String>,
}

impl Mockup {
    pub fn new(shot: Shot, path: String, at: i64) -> Self {
        Self {
            shot,
            path,
            at,
            compared: None,
            sent: Vec::new(),
        }
    }

    pub fn found(&self) -> Option<&Compared> {
        self.compared.as_ref()?.as_ref().ok()
    }

    pub fn found_mut(&mut self) -> Option<&mut Compared> {
        self.compared.as_mut()?.as_mut().ok()
    }
}

/// A mockup an agent offers. Only the person makes it the mockup.
#[derive(Debug, Clone)]
pub struct Suggestion {
    pub shot: Shot,
    pub path: String,
}

fn decode(handle: &Handle) -> Result<RgbaImage, String> {
    let bad = || "The pictures could not be compared.".to_string();
    let Handle::Bytes(_, bytes) = handle else {
        return Err(bad());
    };
    image::load_from_memory_with_format(bytes, ImageFormat::Png)
        .map(image::DynamicImage::into_rgba8)
        .map_err(|_| bad())
}

/// Scales the mockup to the built picture's size and finds the places that differ.
pub fn compare(mockup: &Handle, built: &Handle) -> Result<Compared, String> {
    let (approved, shown) = (decode(mockup)?, decode(built)?);
    let (width, height) = shown.dimensions();
    let shape = |w: u32, h: u32| w.max(1) as f32 / h.max(1) as f32;
    let (one, other) = (
        shape(approved.width(), approved.height()),
        shape(width, height),
    );
    let shapes_differ = one.max(other) / one.min(other) > SHAPE_SLACK;
    let approved = if approved.dimensions() == (width, height) {
        approved
    } else {
        imageops::resize(&approved, width, height, imageops::FilterType::Triangle)
    };
    let places = differences(&approved, &shown)
        .into_iter()
        .map(|area| Place {
            area,
            name: None,
            ticked: true,
        })
        .collect();
    let mut png = Cursor::new(Vec::new());
    approved
        .write_to(&mut png, ImageFormat::Png)
        .map_err(|_| "The pictures could not be compared.".to_string())?;
    Ok(Compared {
        built: built.id(),
        mockup: Handle::from_bytes(png.into_inner()),
        width,
        height,
        places,
        shapes_differ,
    })
}

fn close(a: &image::Rgba<u8>, b: &image::Rgba<u8>) -> bool {
    a.0.iter().zip(b.0).all(|(a, b)| a.abs_diff(b) <= TOLERANCE)
}

/// Whether `pixel` shows in `other` at most [`SHIFT`] pixels from here.
fn nearby(pixel: &image::Rgba<u8>, other: &RgbaImage, x: u32, y: u32) -> bool {
    let (width, height) = other.dimensions();
    let across = x.saturating_sub(SHIFT)..=(x + SHIFT).min(width - 1);
    (y.saturating_sub(SHIFT)..=(y + SHIFT).min(height - 1))
        .any(|y| across.clone().any(|x| close(pixel, other.get_pixel(x, y))))
}

/// One cell's differing pixels: how many, and the box around them.
#[derive(Clone, Copy, Default)]
struct Cell {
    count: u16,
    area: Option<Area>,
}

fn cells(a: &RgbaImage, b: &RgbaImage) -> (Vec<Cell>, usize) {
    let across = a.width().div_ceil(CELL) as usize;
    let mut cells = vec![Cell::default(); across * a.height().div_ceil(CELL) as usize];
    for (x, y, pixel) in a.enumerate_pixels() {
        let other = b.get_pixel(x, y);
        if close(pixel, other) || (nearby(pixel, b, x, y) && nearby(other, a, x, y)) {
            continue;
        }
        let cell = &mut cells[(y / CELL) as usize * across + (x / CELL) as usize];
        let here = Area { x, y, w: 1, h: 1 };
        cell.count = cell.count.saturating_add(1);
        cell.area = Some(cell.area.map_or(here, |held| held.joined(here)));
    }
    (cells, across)
}

/// One pass of joining every box with those within `gap` of it, until none are.
fn merged(mut boxes: Vec<Area>, gap: u32) -> Vec<Area> {
    loop {
        let before = boxes.len();
        let mut out: Vec<Area> = Vec::new();
        for area in boxes {
            match out.iter_mut().find(|held| held.near(area, gap)) {
                Some(held) => *held = held.joined(area),
                None => out.push(area),
            }
        }
        if out.len() == before {
            return out;
        }
        boxes = out;
    }
}

/// Four small boxes at the corners of one rectangle are one place: a button or card with other corners.
fn corners_joined(mut boxes: Vec<Area>) -> Vec<Area> {
    let small = |area: &Area| area.w <= CORNER_MOST && area.h <= CORNER_MOST;
    let level = |a: u32, b: u32| a.abs_diff(b) <= CELL;
    let mut at = 0;
    while at < boxes.len() {
        let one = boxes[at];
        let find = |wanted: &dyn Fn(&Area) -> bool| {
            boxes.iter().position(|other| small(other) && wanted(other))
        };
        let right = find(&|b| b.x > one.x + one.w && level(b.y, one.y));
        let below = find(&|b| b.y > one.y + one.h && level(b.x, one.x));
        let last = right.zip(below).and_then(|(right, below)| {
            let (right, below) = (boxes[right], boxes[below]);
            find(&|b| level(b.x, right.x) && level(b.y, below.y))
        });
        if let (true, Some(right), Some(below), Some(last)) = (small(&one), right, below, last) {
            let four = [at, right, below, last];
            let whole = four.iter().fold(one, |held, i| held.joined(boxes[*i]));
            boxes = boxes
                .iter()
                .enumerate()
                .filter(|(i, _)| !four.contains(i))
                .map(|(_, area)| *area)
                .chain([whole])
                .collect();
            at = 0;
        } else {
            at += 1;
        }
    }
    boxes
}

/// The places where two pictures of one size differ, at most [`PLACES_MAX`], top to bottom.
pub fn differences(a: &RgbaImage, b: &RgbaImage) -> Vec<Area> {
    if a.dimensions() != b.dimensions() || a.width() == 0 || a.height() == 0 {
        return Vec::new();
    }
    let (cells, across) = cells(a, b);
    let mut taken = vec![false; cells.len()];
    let mut boxes = Vec::new();
    let on = |at: usize| cells[at].count >= CELL_LEAST;
    for start in 0..cells.len() {
        if taken[start] || !on(start) {
            continue;
        }
        taken[start] = true;
        let (mut open, mut area) = (vec![start], cells[start].area);
        while let Some(at) = open.pop() {
            let (x, y) = (at % across, at / across);
            for ny in y.saturating_sub(1)..=y + 1 {
                for nx in x.saturating_sub(1)..=(x + 1).min(across - 1) {
                    let next = ny * across + nx;
                    if next < cells.len() && !taken[next] && on(next) {
                        taken[next] = true;
                        open.push(next);
                        area = area.zip(cells[next].area).map(|(a, b)| a.joined(b));
                    }
                }
            }
        }
        boxes.extend(area);
    }
    let mut gap = NEAR;
    let mut boxes = corners_joined(merged(boxes, gap));
    while boxes.len() > PLACES_MAX {
        gap *= 2;
        boxes = merged(boxes, gap);
    }
    boxes.sort_by_key(|area| (area.y, area.x));
    boxes
}

/// Where a place lies, such as "top right".
pub fn where_at(area: Area, width: u32, height: u32) -> &'static str {
    let third = |middle: u32, whole: u32| (middle * 3 / whole.max(1)).min(2) as usize;
    let across = third(area.x + area.w / 2, width);
    let down = third(area.y + area.h / 2, height);
    [
        ["top left", "top", "top right"],
        ["left", "middle", "right"],
        ["bottom left", "bottom", "bottom right"],
    ][down][across]
}

/// What a place is called: its name, or its number and where it lies.
pub fn called(compared: &Compared, at: usize) -> String {
    let Some(place) = compared.places.get(at) else {
        return String::new();
    };
    match &place.name {
        Some((name, _)) => name.clone(),
        None => format!(
            "Place {}, {}",
            at + 1,
            where_at(place.area, compared.width, compared.height)
        ),
    }
}

/// A place's edges as percentages of the picture: left, top, width and height.
pub fn percent(compared: &Compared, area: Area) -> [u32; 4] {
    let of = |part: u32, whole: u32| (part * 100 + whole / 2) / whole.max(1);
    [
        of(area.x, compared.width),
        of(area.y, compared.height),
        of(area.w, compared.width),
        of(area.h, compared.height),
    ]
}

/// A name as it may be kept: one short plain line.
pub fn name(text: &str) -> Option<String> {
    let text = text.trim();
    let fits =
        !text.is_empty() && text.chars().count() <= NAME_MAX && !text.chars().any(char::is_control);
    fits.then(|| text.to_owned())
}

/// Reads an agent's lines such as "1: Stamps are smaller" into places' positions and names.
pub fn names(lines: &str, places: usize) -> Result<Vec<(usize, String)>, String> {
    let wrong = || {
        format!(
            "Give names as lines such as \"1: Stamps are smaller\", for places 1 to {places}, each at most {NAME_MAX} characters."
        )
    };
    lines
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let (number, words) = line.split_once(':').ok_or_else(wrong)?;
            let number: usize = number.trim().parse().map_err(|_| wrong())?;
            if !(1..=places).contains(&number) {
                return Err(wrong());
            }
            Ok((number - 1, name(words).ok_or_else(wrong)?))
        })
        .collect()
}

/// Puts an agent's names on the places; a name the person wrote stays.
pub fn name_places(compared: &mut Compared, names: Vec<(usize, String)>) {
    for (at, words) in names {
        if let Some(place) = compared.places.get_mut(at) {
            if !matches!(place.name, Some((_, By::Person))) {
                place.name = Some((words, By::Agent));
            }
        }
    }
}

/// What to send the agent about the ticked places; None when nothing is ticked.
pub fn sent_back(title: &str, mockup: &str, built: &str, compared: &Compared) -> Option<String> {
    let ticked: Vec<String> = compared
        .places
        .iter()
        .enumerate()
        .filter(|(_, place)| place.ticked)
        .map(|(at, place)| {
            let [left, top, wide, tall] = percent(compared, place.area);
            format!(
                "({}) {}: {left}% from the left, {top}% from the top, {wide}% wide, {tall}% tall",
                at + 1,
                called(compared, at).trim_end_matches('.')
            )
        })
        .collect();
    let plain = |path: &str| path.chars().filter(|c| !c.is_control()).collect::<String>();
    (!ticked.is_empty()).then(|| {
        format!(
            "About “{title}” in the app: it differs from the mockup I approved. Mockup picture: {}. Your picture: {}. Change these and nothing else: {}. Then try it again and show it with checks_show under the same title.",
            plain(mockup),
            plain(built),
            ticked.join("; ")
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn screen(squares: &[(u32, u32, u32)]) -> RgbaImage {
        let mut picture = RgbaImage::from_pixel(240, 160, Rgba([245, 239, 230, 255]));
        for &(x, y, side) in squares {
            for dy in 0..side {
                for dx in 0..side {
                    picture.put_pixel(x + dx, y + dy, Rgba([90, 58, 41, 255]));
                }
            }
        }
        picture
    }

    #[test]
    fn small_shifts_and_shades_are_ignored_and_real_changes_are_found() {
        let approved = screen(&[(20, 20, 30), (180, 65, 30)]);
        let mut shifted = screen(&[(22, 21, 30), (180, 65, 30)]);
        shifted.put_pixel(0, 0, Rgba([0, 0, 0, 255]));
        for pixel in shifted.pixels_mut() {
            pixel.0[1] = pixel.0[1].saturating_add(10);
        }
        assert!(differences(&approved, &shifted).is_empty());
        let gone = screen(&[(20, 20, 30)]);
        let found = differences(&approved, &gone);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(where_at(found[0], 240, 160), "right");
    }

    #[test]
    fn a_buttons_four_corners_are_one_place_and_unrelated_spots_stay_apart() {
        let corners = [(60, 40, 6), (160, 40, 6), (60, 90, 6), (160, 90, 6)];
        let found = differences(&screen(&[]), &screen(&corners));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].w >= 100 && found[0].h >= 50, "{found:?}");
        let apart = differences(&screen(&[]), &screen(&corners[..3]));
        assert_eq!(apart.len(), 3, "{apart:?}");
    }

    #[test]
    fn many_specks_become_at_most_twelve_places() {
        let squares: Vec<(u32, u32, u32)> = (0..40)
            .map(|n| (4 + (n % 8) * 30, 4 + (n / 8) * 32, 10))
            .collect();
        let found = differences(&screen(&[]), &screen(&squares));
        assert!((1..=PLACES_MAX).contains(&found.len()), "{}", found.len());
    }

    #[test]
    fn an_agents_names_are_bounded_and_never_replace_the_persons() {
        assert_eq!(
            names("2: Pay is low\n", 2),
            Ok(vec![(1, "Pay is low".into())])
        );
        for wrong in [
            "3: none",
            "no number",
            "1: ",
            &format!("1: {}", "a".repeat(81)),
        ] {
            assert!(names(wrong, 2).is_err(), "{wrong}");
        }
        let mut compared = Compared {
            built: Handle::from_rgba(1, 1, vec![0; 4]).id(),
            mockup: Handle::from_rgba(1, 1, vec![0; 4]),
            width: 100,
            height: 100,
            places: vec![Place {
                area: Area {
                    x: 80,
                    y: 0,
                    w: 10,
                    h: 10,
                },
                name: None,
                ticked: true,
            }],
            shapes_differ: false,
        };
        assert_eq!(called(&compared, 0), "Place 1, top right");
        compared.places[0].name = Some(("Mine".into(), By::Person));
        name_places(&mut compared, vec![(0, "Theirs".into())]);
        assert_eq!(called(&compared, 0), "Mine");
        compared.places[0].ticked = false;
        assert!(sent_back("t", "m", "b", &compared).is_none());
    }
}
