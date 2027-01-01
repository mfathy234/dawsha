//! The words over the picture: room signs, names, what a worker says, and the keys of the walk.

use super::building::{Plan, Spot, DEPTH};
use super::camera::Sight;
use super::crew::{Crew, Man};
use super::facts::{Room, Who, Worker};
use super::math::{project, V3};
use super::office::OFFICE;
use super::planning::Board;
use super::review::Review;
use crate::frame::model::State;
use crate::ui::{fit_width, text_width, Role};
use iced::advanced::text::{Alignment, LineHeight, Renderer as _, Shaping, Text, Wrapping};
use iced::advanced::{renderer, Renderer as _};
use iced::alignment::Vertical;
use iced::{Border, Color, Pixels, Point, Rectangle, Renderer, Size};
use std::collections::HashMap;

const PAD: f32 = 9.0;
const NAME: f32 = 132.0;
const DARK: Color = Color::from_rgba8(14, 12, 10, 0.8);
const SIGN: Color = Color::from_rgb8(0x33, 0x25, 0x1d);
const PAPER: Color = Color::from_rgb8(0xf4, 0xe6, 0xd2);
const NEEDS: Color = Color::from_rgb8(0xf5, 0x9a, 0x55);
const DONE: Color = Color::from_rgb8(0x34, 0xd3, 0x99);
const REST: Color = Color::from_rgb8(0xd3, 0xd3, 0xce);
const INK: Color = Color::from_rgb8(0x26, 0x14, 0x08);
/// The bar after a count of tasks, and what the plate takes for it.
const BAR: Size = Size::new(46.0, 5.0);
const BAR_GAP: f32 = 8.0;
const TRACK: Color = Color::from_rgba8(255, 255, 255, 0.22);
/// How far from the person, inside, names are told, and how near is too near.
const NAMED: f32 = 100.0;
const TOO_NEAR: f32 = 12.0;
/// How often a plate goes up to find room.
const LIFTS: usize = 3;
/// Between two plates over the same head.
const APART: f32 = 3.0;
/// From inside, words farther than this are left out.
const FAR: f32 = 150.0;
/// What the card of who stands near takes at the right, with its margins.
const CARD: f32 = 552.0;
/// The plate of the person's own office.
const OWN: Color = Color::from_rgb8(0xe8, 0xc1, 0x5a);
const KEYS: [(&str, &str); 8] = [
    ("W A S D", "walk"),
    ("Drag", "look around"),
    ("Click", "hit"),
    ("R", "another toy"),
    ("E", "open its terminal"),
    ("Space", "jump"),
    ("Shift", "run"),
    ("Esc", "leave"),
];
/// How the person looks around inside: the mouse turns the head, it does once they click, or they drag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Mouse,
    Asks,
    Drag,
}

const CALLED: [(&str, &str); 2] = [
    ("\u{2190} \u{2192}", "who is next"),
    ("Esc", "send everyone back"),
];

/// One piece of words on a plate, by the middle of its lower edge.
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    words: String,
    role: Role,
    ink: Color,
    plate: Color,
    at: Point,
    /// Whose name it is.
    who: Option<Who>,
    /// How far the to-do list the words count has come, drawn as a bar after them.
    share: Option<f32>,
    /// Which plate it is from one picture to the next, also when its words change: whose, and what it tells.
    key: (u64, u8),
    /// How far it went up to make room.
    lift: f32,
    /// Print on something in the room: how high it is, and the part of the picture it stays in. `at` is then its
    /// upper left corner, or its upper right one where the words end there.
    print: Option<(f32, Rectangle)>,
    ends: bool,
}

impl Label {
    /// The same print, ending at its place and not starting there: for words read from right to left.
    pub fn ending(mut self, ends: bool) -> Self {
        self.ends = ends;
        self
    }
}

impl Label {
    /// Whose name stands here, if one does.
    pub fn named(&self, at: Point) -> Option<Who> {
        self.who.filter(|_| self.bounds().contains(at))
    }

    fn size(&self) -> Size {
        let (_, line, _) = self.role.metrics();
        let bar = self.share.map_or(0.0, |_| BAR_GAP + BAR.width);
        Size::new(
            text_width(&self.words, self.role, None) + PAD * 2.0 + bar,
            line + 4.0,
        )
    }

    fn bounds(&self) -> Rectangle {
        let size = self.size();
        let corner = Point::new(self.at.x - size.width / 2.0, self.at.y - size.height);
        Rectangle::new(corner, size)
    }
}

/// How the words find their place.
pub struct Lens<'a> {
    pub sight: &'a Sight,
    pub bounds: Rectangle,
    /// Where the person stands, inside.
    pub inside: Option<(f32, f32)>,
    /// How much taller than the little figures those are who work here: 0 where they are the little figures.
    pub tall: f32,
}

impl Lens<'_> {
    pub fn place(&self, at: V3) -> Option<Point> {
        let far = self
            .inside
            .is_some_and(|(x, z)| (x - at[0]).hypot(z - at[2]) > FAR);
        let (x, y) = project(&self.sight.lens, at).filter(|_| !far)?;
        let shown = (-0.1..1.1).contains(&x) && (-0.1..1.1).contains(&y);
        shown.then(|| {
            Point::new(
                self.bounds.x + x * self.bounds.width,
                self.bounds.y + y * self.bounds.height,
            )
        })
    }
}

fn label(words: &str, role: Role, ink: Color, plate: Color, at: Point) -> Label {
    Label {
        words: fit_width(words, NAME, role, None),
        role,
        ink,
        plate,
        at,
        who: None,
        share: None,
        key: (0, 0),
        lift: 0.0,
        print: None,
        ends: false,
    }
}

/// "3 of 7 tasks" of its to-do list, and the share that is done. A list left over from a turn long past is not told.
fn tasks(worker: &Worker) -> Option<(String, f32)> {
    let (done, total) = (worker.done.min(worker.total), worker.total);
    if total == 0 || (done == total && worker.state == State::Idle) {
        return None;
    }
    let word = if total == 1 { "task" } else { "tasks" };
    Some((
        format!("{done} of {total} {word}"),
        done as f32 / total as f32,
    ))
}

fn name_plate(worker: &Worker) -> String {
    let mut words = fit_width(&worker.name, NAME, Role::Secondary, None);
    if let Some(model) = worker.model.as_deref() {
        words.push_str(" · ");
        words.push_str(model);
    }
    if let Some(team) = worker.team() {
        words.push_str(" · ");
        words.push_str(&team);
    }
    words
}

fn helper_plate(helper: &super::facts::Helper) -> String {
    let mut words = fit_width(&helper.name, NAME, Role::Secondary, None);
    if let Some(model) = helper.model.as_deref() {
        words.push_str(" · ");
        words.push_str(model);
    }
    words
}

fn of_worker(
    lens: &Lens<'_>,
    plan: &Plan,
    worker: &Worker,
    man: &Man,
    cry: Option<&str>,
) -> Vec<Label> {
    let mut labels = Vec::new();
    let desk = plan.desk(man.room, man.desk).filter(|_| man.seated);
    let high = if man.called() { man.up() } else { 0.0 } + 27.0 + lens.tall * 0.3;
    let near = lens
        .inside
        .map(|(x, z)| (x - man.walk.x).hypot(z - man.walk.z));
    let place = match desk {
        // Inside, names stand over the heads: before the desk they would be under the person's feet.
        _ if near.is_some() => near
            .filter(|far| (TOO_NEAR..NAMED).contains(far))
            .and_then(|_| lens.place([man.walk.x, high, man.walk.z])),
        Some((x, z)) => {
            // Before its helpers, not over them.
            lens.place([x, 0.0, z + 27.0])
        }
        // Before the table and who stands round it.
        None if man.huddles() => lens.place([man.walk.x, 0.0, man.walk.z + 33.0]),
        None => lens.place([man.walk.x, 17.0 + lens.tall, man.walk.z]),
    };
    labels.extend(place.map(|at| {
        let mut name = label(&worker.name, Role::Secondary, Color::WHITE, DARK, at);
        name.who = Some(Who::lead(worker.id));
        name.key = (worker.id, 1);
        name.words = name_plate(worker);
        name
    }));
    let head = lens.place([man.walk.x, high, man.walk.z]);
    let told = near.is_none_or(|far| (TOO_NEAR..NAMED).contains(&far));
    let tasks = tasks(worker)
        .filter(|_| told)
        .zip(head)
        .map(|((words, share), at)| Label {
            share: Some(share),
            key: (worker.id, 2),
            ..label(&words, Role::Label, Color::WHITE, DARK, at)
        });
    let under = tasks
        .as_ref()
        .map_or(0.0, |tasks| tasks.size().height + APART);
    labels.extend(tasks);
    if let Some(words) = cry.or_else(|| worker.tag()) {
        let plate = match worker.state {
            _ if cry.is_some() => PAPER,
            _ if worker.limited => REST,
            State::Needs => NEEDS,
            _ => DONE,
        };
        let over = head.map(|at| Point::new(at.x, at.y - under));
        labels.extend(over.map(|at| Label {
            key: (worker.id, 3),
            ..label(words, Role::Label, INK, plate, at)
        }));
    }
    labels
}

/// The name and the model of a helper, over its own head for whoever stands near it.
fn of_helper(lens: &Lens<'_>, rooms: &[Room], who: Who, (x, z): (f32, f32)) -> Option<Label> {
    let key = who.helper?;
    let far = lens.inside.map(|(px, pz)| (px - x).hypot(pz - z))?;
    let mut all = rooms.iter().flat_map(|room| &room.desks);
    let lead = all.find(|worker| worker.id == who.session)?;
    let helper = lead.helpers.iter().find(|helper| helper.key == key)?;
    let at = lens
        .place([x, 21.0 + lens.tall, z])
        .filter(|_| (TOO_NEAR..NAMED).contains(&far))?;
    Some(Label {
        words: helper_plate(helper),
        key: (key, 5),
        ..label("", Role::Secondary, Color::WHITE, DARK, at)
    })
}

/// How far the tasks of the one on the step are, right over the head.
fn before_the_desk(lens: &Lens<'_>, rooms: &[Room], crew: &Crew, turn: u64) -> Option<Label> {
    let mut all = rooms.iter().flat_map(|room| &room.desks);
    let worker = all.find(|worker| worker.id == turn)?;
    let man = crew.men.get(&turn)?;
    let ((words, share), at) =
        tasks(worker).zip(lens.place([man.walk.x, man.up() + 19.0 + lens.tall, man.walk.z]))?;
    Some(Label {
        share: Some(share),
        key: (turn, 2),
        ..label(&words, Role::Label, Color::WHITE, DARK, at)
    })
}

/// Words printed on something in the room: plain, without a plate, as high as `size` and never outside `within`.
pub fn printed(words: String, at: Point, size: f32, within: Rectangle, ink: Color) -> Label {
    Label {
        words,
        at,
        ink,
        print: Some((size, within)),
        ..label("", Role::Label, ink, Color::TRANSPARENT, at)
    }
}

/// The words of this moment, those of the workers over the signs.
pub fn labels(
    lens: &Lens<'_>,
    plan: &Plan,
    (rooms, boards): (&[Room], &[Board]),
    crew: &Crew,
) -> Vec<Label> {
    let mut labels = Vec::new();
    // Whoever stands in a planning room needs no sign of it over its board.
    let own = lens.inside.and_then(|(x, z)| plan.board_at(x, z));
    let signed = |spot: &&Spot| spot.board.is_none() || spot.board != own;
    for (which, spot) in plan
        .spots
        .iter()
        .enumerate()
        .filter(|(_, spot)| signed(spot))
    {
        // Under the ceiling for whoever is inside, over the wall for whoever looks from outside.
        let high = match lens.inside {
            Some(_) => 35.0,
            None if spot.upper => 44.0,
            None => 40.0,
        };
        let name = spot
            .room
            .and_then(|at| rooms.get(at))
            .map(|r| r.name.clone());
        let board = spot.board.and_then(|at| boards.get(at));
        let name = name.or_else(|| board.map(|board| format!("Plan: {}", board.name)));
        let place = lens.place([spot.x + 22.0, high, spot.z]);
        if let Some((name, at)) = name.zip(place) {
            labels.push(Label {
                key: (which as u64, 0),
                ..label(&name, Role::CardTitle, PAPER, SIGN, at)
            });
        }
    }
    if let Some(at) = lens.place([26.0 - OFFICE, 46.0, -1.0]) {
        labels.push(Label {
            key: (u64::MAX, 0),
            ..label("Your office", Role::CardTitle, INK, OWN, at)
        });
    }
    // The one who steps up has the word; the card beside them has the name.
    let turn = crew.review.as_ref().and_then(Review::now);
    let turn = turn.filter(|_| lens.inside.is_some());
    if let Some(turn) = turn {
        labels.extend(before_the_desk(lens, rooms, crew, turn));
    }
    let told = rooms.iter().flat_map(|room| &room.desks);
    for worker in told.filter(|_| turn.is_none()) {
        if let Some(man) = crew.men.get(&worker.id) {
            let cry = crew.cry(Who::lead(worker.id));
            labels.extend(of_worker(lens, plan, worker, man, cry));
        }
    }
    for (who, [x, _, z]) in crew.everybody(rooms, plan) {
        let cry = crew.cry(who).filter(|_| who.helper.is_some());
        labels.extend(of_helper(lens, rooms, who, (x, z)).filter(|_| turn.is_none()));
        let place = cry.and_then(|words| Some((words, lens.place([x, 17.0 + lens.tall, z])?)));
        labels.extend(place.map(|(words, at)| Label {
            key: (who.helper.unwrap_or(who.session), 4),
            ..label(words, Role::Label, INK, PAPER, at)
        }));
    }
    debug_assert!(plan.spots.iter().all(|spot| spot.z < DEPTH));
    apart(labels)
}

/// How far each plate stands over its own place now, so that it glides there.
#[derive(Debug, Default)]
pub struct Lifts(HashMap<(u64, u8), f32>);

impl Lifts {
    /// Moves the plates on by `dt`. Says whether one is still on its way.
    pub fn ease(&mut self, labels: &mut [Label], dt: f32, still: bool) -> bool {
        let share = if still { 1.0 } else { 1.0 - (-dt * 14.0).exp() };
        let mut moves = false;
        let mut now = HashMap::with_capacity(labels.len());
        for label in labels {
            let was = self.0.get(&label.key).copied().unwrap_or(label.lift);
            let mut lift = was + (label.lift - was) * share;
            if (label.lift - lift).abs() < 0.3 {
                lift = label.lift;
            }
            moves |= lift != label.lift;
            label.at.y += label.lift - lift;
            now.insert(label.key, lift);
        }
        self.0 = now;
        moves
    }
}

/// What matters more keeps its place; what would cover it moves a little, or is left out when that does not help.
/// The first is drawn first.
fn apart(mut labels: Vec<Label>) -> Vec<Label> {
    labels.sort_by_key(|label| match label.plate {
        NEEDS => 0,
        PAPER => 1,
        SIGN | OWN => 5,
        DARK if label.share.is_some() => 4,
        DARK => 3,
        _ => 2,
    });
    let mut placed: Vec<Label> = Vec::with_capacity(labels.len());
    for mut label in labels {
        let own = label.at.y;
        let up = free(&label, &placed, true);
        // A name is never left out: it is what one presses. It goes down where that is nearer.
        let place = if label.who.is_some() {
            let far = |y: &f32| (y - own).abs();
            let down = free(&label, &placed, false);
            let nearest = up.into_iter().chain(down);
            Some(
                nearest
                    .min_by(|a, b| far(a).total_cmp(&far(b)))
                    .unwrap_or(own),
            )
        } else {
            up
        };
        if let Some(y) = place {
            label.at.y = y;
            label.lift = own - y;
            placed.push(label);
        }
    }
    placed.reverse();
    placed
}

/// The nearest height above or below its own where a plate covers none of those `placed`, if it is not too far.
fn free(label: &Label, placed: &[Label], up: bool) -> Option<f32> {
    let mut mine = label.bounds();
    for _ in 0..=LIFTS {
        let met = placed.iter().map(Label::bounds);
        let met = met.filter(|other| other.intersects(&mine));
        mine.y = match if up {
            met.map(|other| other.y).reduce(f32::min)
        } else {
            met.map(|other| other.y + other.height).reduce(f32::max)
        } {
            Some(top) if up => top - APART - mine.height,
            Some(bottom) => bottom + APART,
            None => return Some(mine.y + mine.height),
        };
    }
    None
}

/// "E  Look at Checkout bug", over whoever stands before the person.
pub fn hint(lens: &Lens<'_>, words: &str, at: V3) -> Option<Label> {
    let at = lens.place(at)?;
    // It stays in the picture, however close the person comes.
    let y = at.y.clamp(
        lens.bounds.y + 40.0,
        lens.bounds.y + lens.bounds.height - 60.0,
    );
    let mut hint = label("", Role::SectionTitle, INK, NEEDS, Point::new(at.x, y));
    hint.words = fit_width(&format!("E  {words}"), 260.0, Role::SectionTitle, None);
    // Left of the card at the right, where there is room beside it.
    let half = hint.size().width / 2.0;
    let edge = lens.bounds.x + lens.bounds.width - CARD - half;
    if edge > lens.bounds.x + half {
        hint.at.x = hint.at.x.min(edge);
    }
    hint.at.x = hint.at.x.max(lens.bounds.x + half + PAD);
    Some(hint)
}

fn plate(renderer: &mut Renderer, bounds: Rectangle, color: Color) {
    renderer.fill_quad(
        renderer::Quad {
            bounds,
            border: Border::default().rounded(bounds.height / 2.0),
            ..renderer::Quad::default()
        },
        color,
    );
}

fn write(renderer: &mut Renderer, words: &str, role: Role, ink: Color, at: Point, clip: Rectangle) {
    let (size, line, _) = role.metrics();
    let face = ((role, size, line), Alignment::Left);
    sized(renderer, words, face, ink, at, clip);
}

/// The same in the font of `role`, as large as asked.
fn sized(
    renderer: &mut Renderer,
    words: &str,
    ((role, size, line), side): ((Role, f32, f32), Alignment),
    ink: Color,
    at: Point,
    clip: Rectangle,
) {
    let font = crate::ui::typo::font_for(words, role.metrics().2);
    renderer.fill_text(
        Text {
            content: words.to_string(),
            bounds: Size::new(f32::INFINITY, line),
            size: Pixels(size),
            line_height: LineHeight::Absolute(Pixels(line)),
            font,
            align_x: side,
            align_y: Vertical::Top,
            shaping: Shaping::Advanced,
            wrapping: Wrapping::None,
        },
        at,
        ink,
        clip,
    );
}

/// What is printed in the room, under every plate: each piece only where it belongs.
fn prints(renderer: &mut Renderer, labels: &[Label], clip: Rectangle) {
    renderer.with_layer(clip, |renderer| {
        for label in labels {
            let part = label
                .print
                .and_then(|(size, within)| Some((size, clip.intersection(&within)?)));
            if let Some((size, within)) = part {
                let face = (label.role, size, size * 1.2);
                let side = if label.ends {
                    Alignment::Right
                } else {
                    Alignment::Left
                };
                sized(
                    renderer,
                    &label.words,
                    (face, side),
                    label.ink,
                    label.at,
                    within,
                );
            }
        }
    });
}

pub fn draw(renderer: &mut Renderer, labels: &[Label], clip: Rectangle) {
    if labels.iter().any(|label| label.print.is_some()) {
        prints(renderer, labels, clip);
    }
    // Each has a layer of its own, or the words of one would show through the plate of the next.
    for label in labels.iter().filter(|label| label.print.is_none()) {
        let bounds = label.bounds();
        if clip.intersection(&bounds).is_none() {
            continue;
        }
        renderer.with_layer(clip, |renderer| {
            plate(renderer, bounds, label.plate);
            let at = Point::new(bounds.x + PAD, bounds.y + 2.0);
            write(renderer, &label.words, label.role, label.ink, at, clip);
            if let Some(share) = label.share {
                let bar = Rectangle::new(
                    Point::new(
                        bounds.x + bounds.width - PAD - BAR.width,
                        bounds.center_y() - BAR.height / 2.0,
                    ),
                    BAR,
                );
                plate(renderer, bar, TRACK);
                if share > 0.0 {
                    let width = (BAR.width * share).max(BAR.height);
                    plate(renderer, Rectangle { width, ..bar }, DONE);
                }
            }
        });
    }
}

/// What stands here when Dawsha draws without the graphics card, which the building needs.
pub fn no_card(renderer: &mut Renderer, ink: Color, area: Rectangle) {
    let lines = [
        ("The workshop needs the graphics card", Role::DialogTitle),
        (
            crate::system_words::on(
                "Dawsha draws without it on this PC.",
                "Dawsha draws without it on this Mac.",
            ),
            Role::Body,
        ),
    ];
    let mut y = area.center_y() - 24.0;
    for (words, role) in lines {
        let x = area.center_x() - text_width(words, role, None) / 2.0;
        write(renderer, words, role, ink, Point::new(x, y), area);
        y += role.metrics().1 + 6.0;
    }
}

/// The keys of the walk along the lower edge, or those of the review, beside a card that takes `card` at the right.
pub fn keys(renderer: &mut Renderer, area: Rectangle, called: bool, card: f32, look: Look) {
    const BETWEEN: f32 = 16.0;
    const GAP: f32 = 5.0;
    let wide = |words: &str, role| text_width(words, role, None).ceil();
    let long = |keys: &[(&str, &str)]| -> f32 {
        let one = |(key, does): &(&str, &str)| {
            wide(key, Role::CardTitle) + GAP + wide(does, Role::Body) + BETWEEN
        };
        keys.iter().map(one).sum::<f32>() + BETWEEN
    };
    // Where there is no room for all, the least needed go; the way out stays.
    let (all, free): (&[_], f32) = if called {
        (&CALLED, area.width - card)
    } else {
        (&KEYS, area.width)
    };
    let mut shown = all.to_vec();
    match look {
        _ if called => {}
        Look::Mouse => shown[1].0 = "Mouse",
        Look::Asks => shown = vec![("Click", "look around"), ("Esc", "leave")],
        Look::Drag => {}
    }
    while shown.len() > 2 && long(&shown) > free - BETWEEN {
        shown.remove(shown.len() - 2);
    }
    let size = Size::new(long(&shown), 32.0);
    let corner = Point::new(
        area.x + ((free - size.width) / 2.0).max(PAD),
        area.y + area.height - size.height - 14.0,
    );
    renderer.with_layer(area, |renderer| {
        plate(renderer, Rectangle::new(corner, size), DARK);
        let mut x = corner.x + BETWEEN;
        for (key, does) in shown {
            let y = corner.y + 6.0;
            write(
                renderer,
                key,
                Role::CardTitle,
                Color::WHITE,
                Point::new(x, y),
                area,
            );
            x += wide(key, Role::CardTitle) + GAP;
            write(renderer, does, Role::Body, PAPER, Point::new(x, y), area);
            x += wide(does, Role::Body) + BETWEEN;
        }
    });
}

/// The middle of the picture, where a blow goes while the pointer is not shown.
pub fn aim(renderer: &mut Renderer, area: Rectangle) {
    let dot = |size: f32| {
        let corner = area.center() - iced::Vector::new(size / 2.0, size / 2.0);
        Rectangle::new(corner, Size::new(size, size))
    };
    renderer.with_layer(area, |renderer| {
        plate(renderer, dot(7.0), DARK);
        plate(renderer, dot(4.0), Color::WHITE);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_plate_shows_a_known_model_and_omits_an_unknown_one() {
        let mut worker = Worker {
            id: 1,
            name: "Checkout bug".into(),
            model: None,
            kind: crate::pane::Kind::Claude,
            state: State::Working,
            limited: false,
            done: 0,
            total: 0,
            notes: 0,
            kept: false,
            helpers: Vec::new(),
        };
        worker.model = Some("Opus 5.6".into());
        assert_eq!(name_plate(&worker), "Checkout bug · Opus 5.6");
        worker.model = None;
        assert_eq!(name_plate(&worker), "Checkout bug");
    }

    #[test]
    fn plates_of_two_sessions_with_one_name_come_to_rest() {
        let plate = |id: u64, x: f32| Label {
            key: (id, 1),
            who: Some(Who::lead(id)),
            ..label("api", Role::Secondary, PAPER, DARK, Point::new(x, 300.0))
        };
        let mut lifts = Lifts::default();
        let mut far = vec![plate(1, 100.0), plate(2, 400.0)];
        assert!(!lifts.ease(&mut far, 0.016, false));

        // One went up to make room for the other: it glides there, and then nothing moves any more.
        let near = || apart(vec![plate(1, 100.0), plate(2, 104.0)]);
        assert_eq!(near().len(), 2);
        assert!(lifts.ease(&mut near(), 0.016, false));
        let moves = (0..120).filter(|_| lifts.ease(&mut near(), 0.016, false));
        assert!(moves.count() < 60);
    }
}
