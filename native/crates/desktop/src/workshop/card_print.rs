//! The words on the cards of a planning board, printed on them for whoever stands in the room and near enough to
//! read: the title beside the agent's colour, and the line under it. Nothing of it leaves its card, and what
//! somebody or the table stands before is left out.

use super::building::Spot;
use super::labels::{printed, Label, Lens};
use super::math::{project, V3};
use super::planning::{self, Board, Card, Column, CARD, NOTE, TITLE, WORDS};
use super::planning_draw::TOO_NEAR;
use super::stage::View;
use super::world::World;
use crate::ui::{fit_width, Role};
use iced::{Color, Point, Rectangle, Size};

const INK: Color = Color::from_rgb8(0x16, 0x30, 0x2c);
const FAINT: Color = Color::from_rgb8(0x5f, 0x73, 0x6b);
/// The colour of "Needs you", dark enough for the pale paper.
const NEEDS: Color = Color::from_rgb8(0xa8, 0x4a, 0x12);
/// How far to each side and how high somebody reaches who may stand before a card: a person, and a little figure.
pub const BODY: ((f32, f32), (f32, f32)) = ((4.6, 23.6), (3.6, 18.0));
/// How far the paper of a card stands out from the board.
const OUT: f32 = 0.3;
/// How far the heading of a column starts from its line, as its cards do, and how high its letters begin and end:
/// clear of the first card, also seen from the side.
const EDGE: f32 = (planning::COLUMN - CARD.0) / 2.0;
const HEADING: (f32, f32) = (34.9, 33.2);
/// The smallest part of the picture a card may take and still be printed on, across and down.
const LEAST: (f32, f32) = (8.0, 3.0);

/// Where a point of the room is in the picture, also beside it; None behind the eyes.
pub fn seen(lens: &Lens<'_>, at: V3) -> Option<Point> {
    let (x, y) = project(&lens.sight.lens, at)?;
    let bounds = lens.bounds;
    Some(Point::new(
        bounds.x + x * bounds.width,
        bounds.y + y * bounds.height,
    ))
}

/// The part of the picture that holds all of these points.
pub fn around(lens: &Lens<'_>, points: &[V3]) -> Option<Rectangle> {
    let mut low = Point::new(f32::MAX, f32::MAX);
    let mut high = Point::new(f32::MIN, f32::MIN);
    for point in points {
        let at = seen(lens, *point)?;
        low = Point::new(low.x.min(at.x), low.y.min(at.y));
        high = Point::new(high.x.max(at.x), high.y.max(at.y));
    }
    let size = Size::new(high.x - low.x, high.y - low.y);
    (!points.is_empty()).then(|| Rectangle::new(low, size))
}

/// What of a line is left beside something that stands before it: the wider side, or nothing.
pub fn spare(line: Rectangle, cover: &Rectangle) -> Option<Rectangle> {
    if !line.intersects(cover) {
        return Some(line);
    }
    let left = cover.x - line.x;
    let right = line.x + line.width - cover.x - cover.width;
    if left.max(right) <= 0.0 {
        return None;
    }
    Some(if left >= right {
        Rectangle {
            width: left,
            ..line
        }
    } else {
        Rectangle {
            x: line.x + line.width - right,
            width: right,
            ..line
        }
    })
}

/// Where in the picture those of the room and its table are, who may stand before the board.
fn covers(lens: &Lens<'_>, world: &World, board: &Board, spot: &Spot) -> Vec<Rectangle> {
    let tall = world.crew.tall;
    let (wide, high) = if tall { BODY.0 } else { BODY.1 };
    let [rx, _, rz] = lens.sight.right;
    let (ex, ez) = (world.camera.x, world.camera.z);
    let mut all = Vec::new();
    let people = world.planners.people(board);
    // Who stands right before the eyes is not drawn, and hides nothing.
    let drawn = |(x, z): (f32, f32)| (x - ex).hypot(z - ez) >= TOO_NEAR;
    for one in people.iter().filter(|one| drawn((one.x, one.z))) {
        let ends = [
            [one.x - rx * wide, 0.0, one.z - rz * wide],
            [one.x + rx * wide, high, one.z + rz * wide],
        ];
        all.extend(around(lens, &ends));
    }
    let (low, top) = planning::table_box(spot.x, spot.z, tall);
    let ends = [low, top];
    let corner = |at: usize| [ends[at & 1][0], ends[(at >> 1) & 1][1], ends[at >> 2][2]];
    let corners: Vec<V3> = (0..8).map(corner).collect();
    all.extend(around(lens, &corners));
    all
}

/// The title and the line under it, on the card that hangs at this place and is `high`.
fn lines(
    lens: &Lens<'_>,
    card: &Card,
    ([x, y, z], high): (V3, f32),
    covers: &[Rectangle],
) -> Vec<Label> {
    let half = CARD.0 / 2.0;
    let corner = |dx: f32, dy: f32| seen(lens, [x + dx * half, y + dy * high / 2.0, z + OUT]);
    let corners = (
        corner(-1.0, 1.0),
        corner(1.0, 1.0),
        corner(-1.0, -1.0),
        corner(1.0, -1.0),
    );
    let (Some(tl), Some(tr), Some(bl), Some(br)) = corners else {
        return Vec::new();
    };
    // Seen from the side a card is no rectangle: the words keep to what is inside it everywhere.
    let (left, right) = (tl.x.max(bl.x), tr.x.min(br.x));
    let (top, bottom) = (tl.y.max(tr.y), bl.y.min(br.y));
    if right - left < LEAST.0 || bottom - top < LEAST.1 {
        return Vec::new();
    }
    let (across, down) = ((right - left) / CARD.0, (bottom - top) / high);
    let room = (CARD.0 - WORDS.0 - WORDS.1) * across;
    let line = |words: &str, (size, under): (f32, f32), ink: Color| {
        let px = (size * down).max(1.0);
        let at = Point::new(left + WORDS.0 * across, top + under * down);
        let tall = (px * 1.2).min(bottom - at.y);
        let within = Rectangle::new(at, Size::new(room, tall));
        let within = covers.iter().try_fold(within, spare)?;
        let role = Role::Label;
        let words = fit_width(words, within.width * role.metrics().0 / px, role, None);
        Some(printed(words, Point::new(within.x, at.y), px, within, ink))
    };
    // A card that is pressed flat between many others has room for its title only.
    let whole = high + 0.01 >= CARD.1;
    let size = TITLE.0.min(high - 0.6).max(0.4);
    let under = if whole {
        TITLE.1
    } else {
        ((high - size * 1.2) / 2.0).max(0.0)
    };
    let title = line(&card.title, (size, under), INK);
    let note_ink = if card.asks { NEEDS } else { FAINT };
    let note = (whole && !card.note.is_empty()).then(|| line(&card.note, NOTE, note_ink));
    title.into_iter().chain(note.flatten()).collect()
}

/// What is printed on the cards of the room the person stands in.
pub fn prints(lens: &Lens<'_>, world: &World, view: &View) -> Vec<Label> {
    let room = lens.inside.and_then(|eye| {
        let spot = world.plan.spot_at(eye.0, eye.1)?;
        Some((eye, spot, view.plans.get(spot.board?)?))
    });
    let Some((eye, spot, board)) = room else {
        return Vec::new();
    };
    let covers = covers(lens, world, board, spot);
    let (high, glass) = (lens.bounds.height, lens.sight.glass[2]);
    let mut all = Vec::new();
    for column in Column::ALL {
        let left = spot.x + planning::LEFT + planning::COLUMN * column.at();
        let right = left + planning::COLUMN;
        let top = spot.z + planning::FACE + OUT;
        let Some(start) = seen(lens, [left + EDGE, HEADING.0, top]) else {
            continue;
        };
        let Some(end) = seen(lens, [right - EDGE, HEADING.0, top]) else {
            continue;
        };
        let Some(lower) = seen(lens, [left + EDGE, HEADING.1, top]) else {
            continue;
        };
        let width = end.x - start.x;
        let size = (lower.y - start.y).abs().max(1.0);
        let within = Rectangle::new(start, Size::new(width.max(0.0), size * 1.25));
        let count = board
            .cards
            .iter()
            .filter(|card| card.column == column)
            .count();
        let words = format!("{} {count}", column.name());
        let within = covers.iter().try_fold(within, spare);
        if let Some(within) = within {
            let words = fit_width(
                &words,
                within.width * Role::CardTitle.metrics().0 / size,
                Role::CardTitle,
                None,
            );
            all.push(printed(
                words,
                Point::new(within.x, start.y),
                size,
                within,
                INK,
            ));
        }
    }
    for card in &board.cards {
        let hangs = world.planners.hangs(board, card);
        let read = hangs.filter(|(at, _)| planning::legible(eye, *at, high, glass));
        if let Some(hangs) = read {
            all.extend(lines(lens, card, hangs, &covers));
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_keep_to_the_side_of_whoever_stands_before_their_card() {
        let line = Rectangle::new(Point::new(100.0, 50.0), Size::new(200.0, 12.0));
        let at = |x: f32, wide: f32| Rectangle::new(Point::new(x, 0.0), Size::new(wide, 400.0));
        assert_eq!(spare(line, &at(400.0, 50.0)), Some(line));
        assert_eq!(
            spare(line, &at(250.0, 100.0)).map(|l| (l.x, l.width)),
            Some((100.0, 150.0))
        );
        assert_eq!(
            spare(line, &at(60.0, 100.0)).map(|l| (l.x, l.width)),
            Some((160.0, 140.0))
        );
        assert_eq!(spare(line, &at(50.0, 300.0)), None);
    }
}
