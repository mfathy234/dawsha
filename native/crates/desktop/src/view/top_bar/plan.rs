//! What the top bar shows at one width, and the order in which it gives things up.

use super::pages::waiting;
use super::{has_more, is_sessions, limits, more_waiting, LAYOUTS};
use crate::app::page_bar::open_page;
use crate::app::App;
use crate::page_bar::Page;
use crate::ui::tokens::{H_LG, H_MD, ICON_MD, ICON_SM, SP1, SP2, SP3, SP4, SP_H};
use crate::ui::{self, Role};
use crate::updates::{pill_label, show_pill};

/// Under this width the views are icons.
const ICONS_UNDER: f32 = 1100.0;
/// Under this width New session is its icon.
const LONG_NEW_UNDER: f32 = 1280.0;
/// Up to this width View has no word.
const BARE_UP_TO: f32 = 900.0;

const NEEDS: f32 = 104.0;
/// What stays free to move the window by, when it has no title bar of Windows'.
const GRIP: f32 = 80.0;
/// The line between the layouts and the limits, with the room round it.
pub(super) const SEAM: f32 = 2.0 * SP2 + 1.0;
const NEW_LONG: f32 = 150.0;
const NEW_SHORT: f32 = 60.0;
pub(super) const UPDATE_SHORT: &str = "Update";

/// How much of the update button stands on the bar.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Update {
    Full,
    Short,
    Icon,
}

/// What the bar shows at one width.
pub(super) struct Plan {
    /// The views other than the current one are icons.
    pub icons: bool,
    pub long_new: bool,
    /// What stands beside each agent's mark.
    pub limits: limits::Parts,
    pub view_button: bool,
    pub view_word: bool,
    pub rings: bool,
    pub update: Update,
    /// Pages that stand in More for now: the window is too narrow for them.
    pub folded: Vec<Page>,
    nav: f32,
}

impl Plan {
    /// How far the View button's end is from the window's end: its menu hangs there.
    pub(super) fn view_menu_end(&self, app: &App) -> f32 {
        app.caption_room() + SP4 + new_width(self) + SP2 + tools_width(app, self) + SEAM
    }
}

/// The width a view's pill takes in the switch, with the gap after it.
fn view_width(label: &str) -> f32 {
    // Any page can be the open one, whose name may be written larger.
    let open = ui::text_width(label, ui::nav::word(true), None);
    let arrow = if ui::paper::stuff() == Some(ui::paper::Stuff::Pixel) {
        ui::paper::ARROW + SP1
    } else {
        0.0
    };
    ui::text_width(label, Role::Label, None).max(open) + arrow + 2.0 * SP3 + SP_H
}

/// The width More takes at the end of the switch, in words or as its icon; nothing while no page is hidden.
fn more_width(app: &App, folded: &[Page], icon: bool) -> f32 {
    if !has_more(app, folded) {
        return 0.0;
    }
    let count = if more_waiting(app, folded) > 0 {
        ui::nav::COUNT_ROOM
    } else {
        0.0
    };
    let face = if icon {
        ICON_MD + 2.0 * SP2
    } else {
        ui::text_width("More", Role::Label, None) + SP3 + SP2 + SP1 + ICON_SM
    };
    face + count + SP_H
}

/// The rings, the account and the four tools, with the gaps between them.
fn tools_width(app: &App, plan: &Plan) -> f32 {
    let mut sum = 4.0 * (H_LG + SP1);
    if plan.rings {
        sum += limits::width(&limits::usage(app), plan.limits) + SP3;
    }
    if limits::face(app).is_some() {
        sum += limits::FACE + SP1;
    }
    sum
}

fn new_width(plan: &Plan) -> f32 {
    if plan.long_new {
        // The capitals of Front page are wider.
        NEW_LONG + (ui::text_width("New session", Role::Action, None) - 84.0).max(0.0)
    } else {
        NEW_SHORT
    }
}

fn view_button_width(word: bool) -> f32 {
    if word {
        let role = if ui::paper::sharp() {
            Role::Action
        } else {
            Role::Head
        };
        ui::text_width("View", role, None) + 2.0 * SP3 + 20.0
    } else {
        H_MD
    }
}

fn need(app: &App, plan: &Plan) -> f32 {
    let mut sum = 2.0 * SP4 + H_MD + plan.nav + tools_width(app, plan);
    sum += new_width(plan) + 6.0 * SP2;
    if is_sessions(app.layout) && !app.show_settings {
        sum += ui::nav::layout_switch_width(LAYOUTS.len()) + SEAM;
    }
    if plan.view_button {
        sum += view_button_width(plan.view_word) + SP1;
    }
    if app.waiting > 0 {
        sum += NEEDS;
    }
    if show_pill(&app.update) {
        let words = |label: &str| ui::text_width(label, Role::Label, None) + 2.0 * SP3 + SP2;
        sum += match plan.update {
            Update::Full => words(&pill_label(&app.update)),
            Update::Short => words(UPDATE_SHORT),
            Update::Icon => H_LG + SP2,
        };
    }
    sum
}

/// Decides what fits. In order: the views' words, the words of New session, the View word, the update's words, the
/// emptier limit of each agent, the usage numbers, and last the pages at the end, which go into More. The page on
/// screen, Sessions, the agents' marks and one ring each always stay.
pub(super) fn plan(app: &App, width: f32) -> Plan {
    let grip = if app.title_bar.merged { GRIP } else { 0.0 };
    let width = width - app.caption_room() - grip;
    let open = open_page(app);
    let pages = app.settings.pages.in_bar(open);
    let words: f32 = pages
        .iter()
        .map(|page| {
            let counted = open != Some(*page) && waiting(app, *page) > 0;
            let count = if counted { ui::nav::COUNT_ROOM } else { 0.0 };
            view_width(page.label()) + count
        })
        .sum::<f32>()
        + more_width(app, &[], false);
    let current = open.map_or(0.0, |page| view_width(page.label()));
    let shown = if current > 0.0 { 1.0 } else { 0.0 };
    let icons_without = |folded: &[Page]| {
        let icons = (pages.len() - folded.len()) as f32 - shown;
        icons * (H_LG + SP_H) + current + more_width(app, folded, true)
    };
    let as_icons = icons_without(&[]);
    let mut plan = Plan {
        icons: width < ICONS_UNDER,
        long_new: width >= LONG_NEW_UNDER,
        limits: limits::Parts {
            words: true,
            both: true,
        },
        view_button: is_sessions(app.layout) && !app.show_settings,
        view_word: width > BARE_UP_TO,
        rings: !limits::usage(app).is_empty(),
        update: Update::Full,
        folded: Vec::new(),
        nav: words,
    };
    if plan.icons {
        plan.nav = as_icons;
    }
    let steps: [fn(&mut Plan, f32); 7] = [
        |plan, as_icons| {
            plan.icons = true;
            plan.nav = as_icons;
        },
        |plan, _| plan.long_new = false,
        |plan, _| plan.view_word = false,
        |plan, _| plan.update = Update::Short,
        |plan, _| plan.update = Update::Icon,
        |plan, _| plan.limits.both = false,
        |plan, _| plan.limits.words = false,
    ];
    for step in steps {
        if need(app, &plan) <= width {
            break;
        }
        step(&mut plan, as_icons);
    }
    for page in pages.iter().rev() {
        if need(app, &plan) <= width {
            break;
        }
        if *page != Page::Sessions && open != Some(*page) {
            plan.folded.push(*page);
            plan.nav = icons_without(&plan.folded);
        }
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Layout;
    use crate::settings::Settings;

    #[test]
    fn the_bar_fits_beside_the_window_s_own_buttons_at_every_width() {
        let mut app = App::new(None, String::new(), Settings::default());
        app.title_bar.merged = true;
        app.waiting = 1;
        app.settings.pages.show_all();
        for layout in [Layout::Home, Layout::Grid] {
            app.layout = layout;
            for width in (960..=2560).step_by(20) {
                let width = width as f32;
                let plan = plan(&app, width);
                assert!(plan.folded.is_empty() || plan.icons);
                let need = need(&app, &plan);
                let room = width - app.caption_room() - GRIP;
                assert!(need <= room, "{layout:?} at {width}: {need} in {room}");
            }
        }
    }
}
