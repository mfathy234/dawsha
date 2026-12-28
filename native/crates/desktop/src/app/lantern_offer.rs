//! The offer to try Lantern after the update that brought it, and the way back while it is being tried.

use super::{change_settings, App};
use crate::settings::Theme;
use crate::theme::lantern::{changed, Change, Member, Prefs};
use crate::update_check::is_newer;

/// The release that brought Lantern: only a window updated from an older one is offered it, once.
const SINCE: &str = "2.0.6";

/// What the open offer has chosen so far; nothing is applied before "Try it now".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offer {
    pub light: bool,
    pub prefs: Prefs,
}

/// The look to return to while Lantern is being tried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Before {
    pub theme: Theme,
    prefs: Prefs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferMsg {
    Light(bool),
    Colour(Change),
    Notes,
    Dismiss,
    Try,
    Keep,
    GoBack,
}

/// Opens the offer when the version `seen` before this one had no Lantern. Says whether it did.
pub(super) fn open(app: &mut App, seen: &str) -> bool {
    let due = is_newer(SINCE, seen) && !app.settings.theme.is_lantern();
    if due {
        app.lantern_offer = Some(Offer {
            light: app.settings.theme.is_light(),
            prefs: app.settings.lantern,
        });
    }
    due
}

pub(super) fn apply(app: &mut App, message: OfferMsg) {
    match message {
        OfferMsg::Light(light) => {
            app.lantern_offer = app.lantern_offer.map(|offer| Offer { light, ..offer });
        }
        OfferMsg::Colour(change) => {
            app.lantern_offer = app.lantern_offer.map(|offer| Offer {
                prefs: changed(offer.prefs, Member::Lantern, change),
                ..offer
            });
        }
        OfferMsg::Notes => app.whats_new = Some(false),
        OfferMsg::Dismiss => app.lantern_offer = None,
        OfferMsg::Try => {
            let Some(offer) = app.lantern_offer.take() else {
                return;
            };
            app.lantern_before = Some(Before {
                theme: app.settings.theme,
                prefs: app.settings.lantern,
            });
            let theme = if offer.light {
                Theme::LanternLight
            } else {
                Theme::Lantern
            };
            change_settings(app, |s| {
                s.theme = theme;
                s.lantern = offer.prefs;
            });
        }
        OfferMsg::Keep => app.lantern_before = None,
        OfferMsg::GoBack => {
            if let Some(before) = app.lantern_before.take() {
                change_settings(app, |s| {
                    s.theme = before.theme;
                    s.lantern = before.prefs;
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use crate::theme::lantern::Tint;

    #[test]
    fn trying_applies_the_choice_and_going_back_restores_everything() {
        let mut app = App::new(None, String::new(), Settings::default());
        app.settings.theme = Theme::Rain;
        let before = app.settings.lantern;
        assert!(open(&mut app, "2.0.5"));
        apply(&mut app, OfferMsg::Colour(Change::Main(Tint::Blue)));
        assert_eq!(
            app.settings.theme,
            Theme::Rain,
            "nothing applies before Try"
        );
        apply(&mut app, OfferMsg::Try);
        assert_eq!(app.settings.theme, Theme::LanternLight);
        assert_eq!(app.settings.lantern.main, Tint::Blue);
        apply(&mut app, OfferMsg::GoBack);
        assert_eq!(app.settings.theme, Theme::Rain);
        assert_eq!(app.settings.lantern, before);
        assert!(app.lantern_before.is_none() && app.lantern_offer.is_none());
    }

    #[test]
    fn it_is_not_offered_again_or_to_someone_already_on_it() {
        let mut app = App::new(None, String::new(), Settings::default());
        app.settings.theme = Theme::Rain;
        assert!(!open(&mut app, SINCE));
        app.settings.theme = Theme::Lantern;
        assert!(!open(&mut app, "2.0.5"));
    }
}
