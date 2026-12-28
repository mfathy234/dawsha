//! "Reset defaults" at the head of a page, and its question.

use crate::app::settings_reset::{changed, left_alone};
use crate::app::settings_screen::SettingsMsg;
use crate::app::{App, Msg, SettingsSection};
use crate::theme::Palette;
use crate::ui::{self, icons, Ink, Kind, Look, Role};
use iced::widget::{column, Space};
use iced::Element;

/// What the page's reset button does: `None` for a page without one, `Some(None)` when nothing would change.
pub(super) fn press(app: &App) -> Option<Option<Msg>> {
    if app.settings_section == SettingsSection::Shortcuts {
        return Some(crate::view::shortcut_settings::ask_restore(app));
    }
    let names = changed(&app.settings, app.settings_section)?;
    Some((!names.is_empty()).then_some(Msg::SettingsScreen(SettingsMsg::AskReset)))
}

pub(super) fn control<'a>(look: &Look, press: Option<Msg>) -> Element<'a, Msg> {
    ui::btn(look, Kind::Default, "Reset defaults")
        .size(ui::Size::Lg)
        .icon(icons::RESET)
        .on_press_maybe(press)
        .into()
}

/// The question before a page goes back to its defaults: it names every setting that will change.
pub fn layer<'a>(app: &App, p: Palette) -> Option<Element<'a, Msg>> {
    if !(app.show_settings && app.settings_screen.reset_ask) {
        return None;
    }
    let names = changed(&app.settings, app.settings_section)?;
    let look = Look::new(p);
    let page = super::search::name(app.settings_section);
    let mut body = column![ui::tc(
        &look,
        Role::Body,
        Ink::Text2,
        "These go back to their defaults:"
    )]
    .spacing(ui::tokens::SP3);
    body = body.push(ui::tc(&look, Role::Label, Ink::Text, names.join(", ")));
    if let Some(kept) = left_alone(app.settings_section) {
        body = body.push(ui::tc(&look, Role::Secondary, Ink::Text2, kept));
    }
    let send = Msg::SettingsScreen;
    let label = match names.len() {
        1 => "Reset 1 setting".to_string(),
        count => format!("Reset {count} settings"),
    };
    let cancel = ui::btn(&look, Kind::Default, "Cancel").on_press(send(SettingsMsg::CancelReset));
    let confirm = ui::btn(&look, Kind::Primary, label).on_press(send(SettingsMsg::ConfirmReset));
    let dialog = ui::dialog_frame(
        &look,
        format!("Reset {page}?"),
        body.into(),
        vec![cancel.into(), confirm.into()],
    );
    let cancel = send(SettingsMsg::CancelReset);
    Some(ui::modal(&look, Space::new(), dialog, cancel))
}
