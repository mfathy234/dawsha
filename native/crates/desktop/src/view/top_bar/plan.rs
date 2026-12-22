//! What the top bar shows at one width, and the order in which it gives things up.

use super::{is_current, is_sessions, limits, LAYOUTS, VIEWS};
use crate::app::App;
use crate::ui::tokens::{H_LG, H_MD, SP1, SP2, SP3, SP4, SP_H};
use crate::ui::{self, Role};
use crate::updates::show_pill;

/// Under this width the views are icons.
const ICONS_UNDER: f32 = 1100.0;
/// Under this width the layouts are icons.
const WORDS_UNDER: f32 = 1600.0;
/// Under this width New session is its icon.
const LONG_NEW_UNDER: f32 = 1280.0;
/// Up to this width the rings have no agent marks and View no word.
const BARE_UP_TO: f32 = 900.0;

const NEEDS: f32 = 104.0;
const UPDATE: f32 = 128.0;
const NEW_LONG: f32 = 150.0;
const NEW_SHORT: f32 = 60.0;

/// What the bar shows at one width.
pub(super) struct Plan {
    /// The views other than the current one are icons.
    pub icons: bool,
    /// The layouts have their words.
    pub words: bool,
    pub title: bool,
    pub long_new: bool,
    pub account: bool,
    /// The agent marks beside the rings.
    pub marks: bool,
    pub view_button: bool,
    pub view_word: bool,
    pub rings: bool,
    nav: f32,
}

impl Plan {
    /// One small ring per agent instead of each window's lettered ring.
    pub(super) fn compact(&self) -> bool {
        self.icons || !self.long_new
    }

    /// Where the View menu hangs: under its button.
    pub(super) fn view_menu_x(&self) -> f32 {
        SP4 + logo_width(self.title) + SP2 + self.nav + SP2 + layouts_width(self.words) + SP1
    }
}

/// The width a view's pill takes in the switch, with the gap after it.
fn view_width(label: &str) -> f32 {
    ui::text_width(label, Role::Label, None) + 2.0 * SP3 + SP_H
}

fn logo_width(title: bool) -> f32 {
    H_MD + if title { 64.0 } else { 0.0 }
}

fn layouts_width(words: bool) -> f32 {
    ui::nav::layout_switch_width(&LAYOUTS.map(|(label, ..)| label), words)
}

fn view_button_width(word: bool) -> f32 {
    if word {
        ui::text_width("View", Role::Label, None) + 2.0 * SP3 + 20.0
    } else {
        H_MD
    }
}

fn need(app: &App, plan: &Plan) -> f32 {
    let mut sum = 2.0 * SP4 + logo_width(plan.title) + plan.nav + 4.0 * (H_LG + SP1);
    sum += if plan.long_new { NEW_LONG } else { NEW_SHORT };
    sum += 6.0 * SP2;
    if is_sessions(app.layout) {
        sum += layouts_width(plan.words) + SP2;
    }
    if plan.view_button {
        sum += view_button_width(plan.view_word) + SP1;
    }
    if app.waiting > 0 {
        sum += NEEDS;
    }
    if show_pill(&app.update) {
        sum += UPDATE;
    }
    if plan.rings {
        sum += limits::width(&limits::usage(app), plan.compact(), plan.marks) + SP1;
    }
    if let Some(name) = limits::account(app).filter(|_| plan.account) {
        sum += ui::text_width(&name, Role::Label, None) + 2.0 * SP3 + SP1;
    }
    sum
}

/// Decides what fits. In order: the layouts' words, the views' words, the words of New session,
/// the account name with the agent marks, the View word and, as a last resort, the limits.
pub(super) fn plan(app: &App, width: f32) -> Plan {
    let words: f32 = VIEWS.iter().map(|(label, ..)| view_width(label)).sum();
    let current = VIEWS
        .iter()
        .find(|(_, layout, _)| is_current(app, *layout))
        .map_or(0.0, |(label, ..)| view_width(label));
    let shown = if current > 0.0 { 1.0 } else { 0.0 };
    let as_icons = (VIEWS.len() as f32 - shown) * (H_LG + SP_H) + current;
    let mut plan = Plan {
        icons: width < ICONS_UNDER,
        words: width >= WORDS_UNDER,
        title: width > 1720.0,
        long_new: width >= LONG_NEW_UNDER,
        account: limits::account(app).is_some(),
        marks: width > BARE_UP_TO,
        view_button: is_sessions(app.layout),
        view_word: width > BARE_UP_TO,
        rings: !limits::usage(app).is_empty(),
        nav: words,
    };
    if plan.icons {
        plan.nav = as_icons;
    }
    let steps: [fn(&mut Plan, f32); 6] = [
        |plan, _| plan.words = false,
        |plan, as_icons| {
            plan.icons = true;
            plan.nav = as_icons;
        },
        |plan, _| plan.long_new = false,
        |plan, _| {
            plan.account = false;
            plan.marks = false;
        },
        |plan, _| plan.view_word = false,
        |plan, _| plan.rings = false,
    ];
    for step in steps {
        if need(app, &plan) <= width {
            break;
        }
        step(&mut plan, as_icons);
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts_view::{AccountRow, AccountsView, LimitBar};
    use crate::app::Layout;
    use crate::settings::Settings;

    fn filled() -> App {
        let mut app = App::new(None, String::new(), Settings::default());
        app.layout = Layout::Grid;
        let bar = |label: &str, percent: f64| LimitBar {
            label: label.into(),
            percent,
            reset: String::new(),
            resets_at: None,
        };
        app.panel.accounts.view = Some(AccountsView {
            available: true,
            rows: vec![AccountRow {
                id: "one".into(),
                name: "محمد فتحي الكبير".into(),
                label: String::new(),
                email: String::new(),
                plan: None,
                organization: None,
                age: None,
                color: "blue".into(),
                active: true,
                enabled: true,
                needs_login: false,
                limits: vec![bar("5-hour", 82.0), bar("Weekly", 97.0)],
            }],
            ..AccountsView::default()
        });
        app
    }

    #[test]
    fn the_account_name_goes_first_then_the_view_word_and_the_limits_last() {
        let app = filled();
        let mut width = 500.0;
        while width <= 2000.0 {
            let plan = plan(&app, width);
            assert!(
                !plan.account || plan.view_word,
                "{width}: name without View"
            );
            assert!(
                !plan.view_word || plan.rings,
                "{width}: View without limits"
            );
            assert!(
                plan.rings || (!plan.account && !plan.long_new && !plan.view_word),
                "{width}: the limits went before the rest"
            );
            width += 10.0;
        }
        assert!(
            plan(&app, 1000.0).rings,
            "the limits stay on a narrow window"
        );
        assert!(!plan(&app, 1599.0).words);
    }
}
