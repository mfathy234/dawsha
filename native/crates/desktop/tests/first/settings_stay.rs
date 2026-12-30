//! A change in Settings must leave the page where the person was reading.
use dawsha_desktop::app::{App, Msg};
use dawsha_desktop::settings::Settings;
use iced::advanced::renderer::Headless;
use iced::advanced::widget::operation::{Operation, Outcome, Scrollable};
use iced::advanced::{clipboard, mouse, widget};
use iced::{window, Event, Pixels, Point, Rectangle, Size, Vector};
use iced_runtime::user_interface::{Cache, UserInterface};

/// How far the page is scrolled, and where in the window the group at a height of it begins.
#[derive(Default)]
struct Where {
    at: f32,
    scrolled: Option<f32>,
    group: Option<(widget::Id, f32)>,
}

impl Operation<()> for Where {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<()>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&widget::Id>, bounds: Rectangle) {
        let y = bounds.y - self.scrolled.unwrap_or(0.0);
        let here = (y..y + bounds.height).contains(&self.at);
        if let Some(id) = id.filter(|_| here && self.scrolled.is_some() && self.group.is_none()) {
            self.group = Some((id.clone(), y));
        }
    }

    fn scrollable(
        &mut self,
        id: Option<&widget::Id>,
        _bounds: Rectangle,
        _content: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        if id == Some(&widget::Id::new("settings-page")) {
            self.scrolled = Some(translation.y);
        }
    }

    fn finish(&self) -> Outcome<()> {
        Outcome::None
    }
}

/// Changes that touch nothing but this window's own settings.
const HARMLESS: [&str; 9] = [
    "[SetTheme(",
    "[SetAccent(",
    "[Highlight(",
    "[SetClipboardHistory(",
    "[SetConfirmClose(",
    "[SetNotifyNeeds(",
    "[SetWarnUsageLimits(",
    "[SetNotificationSound(",
    "[SetLongCommand",
];

struct Page {
    app: App,
    id: window::Id,
    cache: Cache,
    renderer: iced::Renderer,
}

impl Page {
    /// Draws the window once more, gives it `events`, and tells what they sent and where the page stands.
    fn look(&mut self, events: &[Event], at: Point) -> (Vec<Msg>, Where) {
        let mut sent = Vec::new();
        let mut ui = UserInterface::build(
            dawsha_desktop::view::view(&self.app, self.id),
            Size::new(1366.0, 768.0),
            std::mem::take(&mut self.cache),
            &mut self.renderer,
        );
        let cursor = mouse::Cursor::Available(at);
        let _ = ui.update(
            events,
            cursor,
            &mut self.renderer,
            &mut clipboard::Null,
            &mut sent,
        );
        let mut found = Where {
            at: at.y,
            ..Where::default()
        };
        ui.operate(&self.renderer, &mut found);
        self.cache = ui.into_cache();
        (sent, found)
    }
}

fn wheel(by: f32) -> Event {
    Event::Mouse(mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -by },
    })
}

#[test]
fn a_change_in_settings_leaves_the_page_where_it_was() {
    use dawsha_desktop::app::SettingsSection;
    use dawsha_desktop::appearance::FrameStyle;
    let mut jumped = Vec::new();
    let mut changed = 0;
    for merged in [true, false] {
        for section in [
            SettingsSection::Appearance,
            SettingsSection::Terminal,
            SettingsSection::Notifications,
        ] {
            let renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
                Default::default(),
                Pixels(13.0),
                Some("tiny-skia"),
            ));
            let mut app = App::new(None, String::new(), Settings::default());
            app.settings_file = None;
            app.show_settings = true;
            app.settings_section = section;
            app.title_bar.merged = merged;
            let mut page = Page {
                app,
                id: window::Id::unique(),
                cache: Cache::new(),
                renderer: renderer.expect("software renderer"),
            };
            page.look(&[wheel(60.0)], Point::new(700.0, 400.0));
            for step in 0..240u16 {
                let at = Point::new(
                    420.0 + f32::from(step % 12) * 75.0,
                    90.0 + f32::from(step / 12 % 10) * 66.0,
                );
                if step == 120 {
                    page.look(&[wheel(500.0)], at);
                }
                let press = [
                    Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                    Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
                ];
                let (sent, before) = page.look(&press, at);
                let words = format!("{sent:?}").chars().take(60).collect::<String>();
                if !HARMLESS.iter().any(|name| words.starts_with(name)) {
                    continue;
                }
                changed += 1;
                for message in sent {
                    let _ = dawsha_desktop::app::update(&mut page.app, message);
                }
                let (_, after) = page.look(&[], at);
                let (before, after) = (before.group, after.group);
                if before != after {
                    jumped.push(format!(
                        "{section:?} {merged} {before:?} -> {after:?} {words}"
                    ));
                }
            }
            // Near the top: at the very end of a short page the end itself moves with the frame.
            page.look(&[wheel(-5000.0)], Point::new(700.0, 400.0));
            page.look(&[wheel(10.0)], Point::new(700.0, 400.0));
            for framed in [true, false, true] {
                let (_, before) = page.look(&[], Point::ORIGIN);
                let before = before.scrolled;
                page.app.settings.appearance.frame = if framed {
                    FrameStyle::Sidebar
                } else {
                    FrameStyle::TopBar
                };
                let (_, after) = page.look(&[], Point::ORIGIN);
                let after = after.scrolled;
                if before != after {
                    jumped.push(format!(
                        "{section:?} {merged} framed {framed} {before:?} -> {after:?}"
                    ));
                }
            }
            page.look(&[wheel(60.0)], Point::new(700.0, 400.0));
            // A session that begins to wait brings the row over the page.
            let (_, before) = page.look(&[], Point::ORIGIN);
            let before = before.scrolled;
            page.app.waiting = 1;
            let (_, after) = page.look(&[], Point::ORIGIN);
            let after = after.scrolled;
            if before != after {
                jumped.push(format!(
                    "{section:?} {merged} waiting {before:?} -> {after:?}"
                ));
            }
        }
    }
    assert!(changed > 20, "only {changed} changes were tried");
    assert!(jumped.is_empty(), "{}", jumped.join("\n"));
}
