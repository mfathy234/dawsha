//! The ambient light behind the window on the Lantern family. Lantern has a key light in the main colour, a warm
//! light in the second colour and a soft fill; its sisters' own lights are in `members`. Each picture is made once in code, small, dithered and stretched over the window,
//! and kept until the colours, the page or the state change; a change fades from the old picture to the new one.

use super::look::Look;
use super::motion;
use crate::theme::lantern::Member;
use iced::advanced::image::{self as picture, FilterMethod, Image};
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::Widget;
use iced::advanced::{mouse, renderer, Clipboard, Shell};
use iced::animation::{Animation, Easing};
use iced::widget::image::Handle;
use iced::widget::stack;
use iced::{window, Color, Element, Event, Length, Rectangle, Renderer, Size, Theme};
use std::cell::RefCell;
use std::time::{Duration, Instant};

pub use crate::theme::lantern::lit;

mod members;

/// What the sessions are doing, which picks the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mood {
    /// Sessions are open and none waits.
    Calm,
    /// A session needs the person.
    Needs,
    /// Nothing is running.
    Quiet,
}

/// Where the light falls: Home has the full light, every other page a much weaker one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Scene {
    pub home: bool,
    pub mood: Mood,
}

const WIDTH: u32 = 480;
const HEIGHT: u32 = 300;
const FADE: Duration = Duration::from_millis(600);
/// Settings shows every member of the family at once, beside the window's own light.
const KEPT: usize = Member::ALL.len() + 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    light: bool,
    member: Member,
    scene: Scene,
    base: [u8; 3],
    main: [u8; 3],
    second: [u8; 3],
}

impl Key {
    fn of(look: &Look, scene: Scene) -> Key {
        let (member, [main, second]) = look
            .p
            .lantern
            .map_or((Member::Lantern, [look.key, look.second_key]), |l| {
                (l.member, l.glow)
            });
        // A sister's light is the same on every page, so it is one picture whatever the sessions do.
        let scene = match member {
            Member::Lantern => scene,
            _ => Scene {
                home: true,
                mood: Mood::Calm,
            },
        };
        Key {
            light: look.light,
            member,
            scene,
            base: bytes(look.p.bg),
            main: bytes(main),
            second: bytes(second),
        }
    }
}

fn bytes(color: Color) -> [u8; 3] {
    let [r, g, b, _] = color.into_rgba8();
    [r, g, b]
}

/// One light: an ellipse centred at (`x`, `y`) with radii (`rx`, `ry`), all as shares of the picture, and its
/// strength at shares of the radius. Past the last stop it gives nothing.
struct Lamp {
    at: (f32, f32),
    radii: (f32, f32),
    color: [u8; 3],
    stops: [(f32, f32); 3],
}

impl Lamp {
    fn falling(at: (f32, f32), radii: (f32, f32), color: [u8; 3], strength: f32) -> Lamp {
        let stops = [(0.0, strength), (1.0, 0.0), (1.0, 0.0)];
        Lamp {
            at,
            radii,
            color,
            stops,
        }
    }

    fn held(
        at: (f32, f32),
        radii: (f32, f32),
        color: [u8; 3],
        strength: f32,
        mid: (f32, f32),
    ) -> Lamp {
        let stops = [(0.0, strength), (mid.0, strength * mid.1), (1.0, 0.0)];
        Lamp {
            at,
            radii,
            color,
            stops,
        }
    }

    fn strength(&self, u: f32, v: f32) -> f32 {
        let (dx, dy) = (
            (u - self.at.0) / self.radii.0,
            (v - self.at.1) / self.radii.1,
        );
        let t = (dx * dx + dy * dy).sqrt();
        self.stops
            .windows(2)
            .find(|pair| t <= pair[1].0 && pair[1].0 > pair[0].0)
            .map_or(0.0, |pair| {
                let share = (t - pair[0].0) / (pair[1].0 - pair[0].0);
                pair[0].1 + (pair[1].1 - pair[0].1) * share
            })
    }
}

/// The lamps of a picture, the one at the back first.
fn lamps(key: Key) -> Vec<Lamp> {
    if key.member != Member::Lantern {
        return members::lamps(key);
    }
    let (light, home) = (key.light, key.scene.home);
    let (main_a, second_a, fill_a) = match (light, home) {
        (false, true) => (0.20, 0.18, 0.10),
        (false, false) => (0.09, 0.08, 0.05),
        (true, true) => (0.18, 0.18, 0.12),
        (true, false) => (0.10, 0.10, 0.06),
    };
    let quiet_a = 0.10;
    let (quiet, fill) = if light {
        ([0x8f, 0xa3, 0x9a], [0xe9, 0xb2, 0x5c])
    } else {
        ([0x9a, 0xa8, 0xa0], [0xe0, 0xa4, 0x58])
    };
    let corner = Lamp::falling((1.0, 1.0), (0.46, 0.42), key.main, main_a * 0.33);
    match key.scene.mood {
        Mood::Calm => vec![
            corner,
            Lamp::falling((0.0, 0.0), (0.36, 0.56), fill, fill_a),
            Lamp::held((0.60, 0.02), (0.58, 0.64), key.main, main_a, (0.42, 0.45)),
        ],
        Mood::Needs => vec![
            corner,
            Lamp::held((0.78, 0.0), (0.48, 0.60), key.main, main_a, (0.42, 0.45)),
            Lamp::held(
                (0.30, 0.22),
                (0.34, 0.34),
                key.second,
                second_a,
                (0.45, 0.40),
            ),
        ],
        Mood::Quiet => vec![
            Lamp::falling((0.0, 0.0), (0.36, 0.56), fill, fill_a * 0.6),
            Lamp::held((0.60, 0.02), (0.58, 0.64), quiet, quiet_a, (0.42, 0.45)),
        ],
    }
}

/// A repeatable number from 0 to 1 for a pixel's channel.
fn grain(x: u32, y: u32, salt: u32) -> f32 {
    let mut n = x
        .wrapping_mul(0x9e37_79b1)
        .wrapping_add(y.wrapping_mul(0x85eb_ca6b))
        .wrapping_add(salt.wrapping_mul(0xc2b2_ae35));
    n ^= n >> 15;
    n = n.wrapping_mul(0x2c1b_3c6d);
    n ^= n >> 12;
    n = n.wrapping_mul(0x297a_2d39);
    n ^= n >> 15;
    (n >> 8) as f32 / 16_777_216.0
}

/// The colour at (`u`, `v`), both from 0 to 1, before it is rounded to bytes.
fn shade(key: Key, lamps: &[Lamp], u: f32, v: f32) -> [f32; 3] {
    let mut color = key.base.map(f32::from);
    for lamp in lamps {
        let a = lamp.strength(u, v);
        for (channel, top) in color.iter_mut().zip(lamp.color) {
            *channel += (f32::from(top) - *channel) * a;
        }
    }
    if let Some(sheet) = members::sheet(key) {
        sheet.lay(u, v, &mut color);
    }
    if let Some(ring) = members::ring(key) {
        ring.lay(u, v, &mut color);
    }
    color
}

/// The picture as RGBA bytes, `width` by `height`. Each channel is nudged by under one step, so that a slow
/// fall of light never settles into bands.
fn pixels(key: Key, width: u32, height: u32) -> Vec<u8> {
    let lamps = lamps(key);
    let mut out = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        let v = (y as f32 + 0.5) / height as f32;
        for x in 0..width {
            let u = (x as f32 + 0.5) / width as f32;
            let color = shade(key, &lamps, u, v);
            for (index, channel) in color.into_iter().enumerate() {
                let salt = index as u32 * 2;
                let nudge = grain(x, y, salt) + grain(x, y, salt + 1) - 1.0;
                out.push((channel + nudge).round().clamp(0.0, 255.0) as u8);
            }
            out.push(255);
        }
    }
    out
}

thread_local! {
    static PICTURES: RefCell<Vec<(Key, Handle)>> = const { RefCell::new(Vec::new()) };
}

/// The picture for `key`, made the first time it is asked for.
fn picture_of(key: Key) -> Handle {
    PICTURES
        .with_borrow_mut(|kept| {
            if let Some(at) = kept.iter().position(|(have, _)| *have == key) {
                let found = kept.remove(at);
                kept.push(found);
            } else {
                let handle = Handle::from_rgba(WIDTH, HEIGHT, pixels(key, WIDTH, HEIGHT));
                kept.push((key, handle));
                if kept.len() > KEPT {
                    kept.remove(0);
                }
            }
            kept.last().map(|(_, handle)| handle.clone())
        })
        .unwrap_or_else(|| Handle::from_rgba(1, 1, vec![0, 0, 0, 0]))
}

/// The window's ground under `content`: the theme's base colour and, on Lantern with glass and light on, the
/// ambient light for `scene`.
pub fn ground<'a, M: 'a>(
    look: &Look,
    scene: Scene,
    page: super::paper::Page,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    // The same two layers on every theme, so that choosing Lantern never rebuilds the page over them.
    let under = if look.lit() {
        Element::new(Ambient {
            rules: look.paper().then_some((look.light, Some(page))),
            ..Ambient::of(look, scene, 0.0)
        })
    } else {
        Element::new(Ambient {
            picture: None,
            radius: 0.0,
            rules: None,
        })
    };
    let page = stack![under, content.into()]
        .width(Length::Fill)
        .height(Length::Fill);
    super::card::region(look.p.bg, page)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// The light of `scene` alone, filling its area, its corners rounded by `radius`.
pub fn light<'a, M: 'a>(look: &Look, scene: Scene, radius: f32) -> Element<'a, M> {
    Element::new(Ambient::of(look, scene, radius))
}

impl Ambient {
    fn of(look: &Look, scene: Scene, radius: f32) -> Ambient {
        let key = Key::of(look, scene);
        Ambient {
            picture: Some((key, picture_of(key))),
            radius,
            rules: look.paper().then_some((look.light, None)),
        }
    }
}

struct Ambient {
    radius: f32,
    /// The picture to show; nothing on a theme without the light.
    picture: Option<(Key, Handle)>,
    /// Notebook's rules over it: whether the page is light, and where they are in the window; else a small page's.
    rules: Option<(bool, Option<super::paper::Page>)>,
}

#[derive(Default)]
struct State {
    shown: Option<Key>,
    now: Option<Handle>,
    before: Option<Handle>,
    fade: Option<Animation<bool>>,
    started: bool,
}

impl State {
    /// Takes `picture`; a different one than before fades in over it, unless motion is reduced.
    fn show(&mut self, picture: Option<&(Key, Handle)>) {
        let Some((key, handle)) = picture else {
            *self = State::default();
            return;
        };
        let key = *key;
        if self.shown == Some(key) {
            return;
        }
        let before = self.now.replace(handle.clone());
        if self.shown.is_some() && !motion::reduced() {
            self.before = before;
            self.fade = Some(
                Animation::new(false)
                    .easing(Easing::EaseOutQuint)
                    .duration(FADE)
                    .go(true, Instant::now()),
            );
            self.started = true;
        } else {
            self.before = None;
            self.fade = None;
        }
        self.shown = Some(key);
    }

    fn fading(&self, now: Instant) -> bool {
        self.fade
            .as_ref()
            .is_some_and(|fade| fade.is_animating(now))
    }
}

impl<M> Widget<M, Theme, Renderer> for Ambient {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        let mut state = State::default();
        state.show(self.picture.as_ref());
        tree::State::new(state)
    }
    fn diff(&self, tree: &mut Tree) {
        tree.state
            .downcast_mut::<State>()
            .show(self.picture.as_ref());
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.max())
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let redrawn = matches!(event, Event::Window(window::Event::RedrawRequested(_)));
        if state.fading(Instant::now()) {
            if redrawn || std::mem::take(&mut state.started) {
                shell.request_redraw();
            }
        } else if state.before.take().is_some() {
            state.fade = None;
            shell.request_redraw();
        }
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let mut paint = |handle: &Handle, opacity: f32| {
            let mut image = Image::new(handle.clone())
                .filter_method(FilterMethod::Linear)
                .opacity(opacity);
            image.border_radius = self.radius.into();
            picture::Renderer::draw_image(renderer, image, bounds, bounds);
        };
        let Some(shown) = state.now.as_ref() else {
            return;
        };
        match (&state.before, &state.fade) {
            (Some(before), Some(fade)) if !motion::reduced() => {
                paint(before, 1.0);
                paint(shown, fade.interpolate(0.0, 1.0, Instant::now()));
            }
            _ => paint(shown, 1.0),
        }
        match self.rules {
            Some((light, Some(page))) => super::paper::rule_page(renderer, bounds, light, page),
            Some((light, None)) => super::paper::rule_card(renderer, bounds, light),
            None => {}
        }
    }
}

/// The colours of `look`'s light at points all over the window, for the contrast tests.
#[cfg(test)]
pub(crate) fn samples(look: &Look) -> Vec<Color> {
    const STEPS: u8 = 24;
    let scene = Scene {
        home: true,
        mood: Mood::Calm,
    };
    let key = Key::of(look, scene);
    let lamps = lamps(key);
    let at = |step: u8| f32::from(step) / f32::from(STEPS);
    (0..=STEPS)
        .flat_map(|x| (0..=STEPS).map(move |y| (x, y)))
        .map(|(x, y)| {
            let [r, g, b] = shade(key, &lamps, at(x), at(y)).map(|c| c / 255.0);
            Color::from_rgb(r, g, b)
        })
        .collect()
}

#[cfg(test)]
mod tests;
