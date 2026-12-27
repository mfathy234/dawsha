//! The View menu's rows, the Layouts popover, the hidden-tabs list and "Close all".

use super::send;
use crate::app::sessions::SessionsMsg;
use crate::app::sidebar;
use crate::app::{App, Msg};
use crate::frame::model::State;
use crate::sessions_prefs::GridStyle;
use crate::theme::Palette;
use crate::ui::tokens::{R_MICRO, SP2, SP3, SP4};
use crate::ui::{self, icons, Anchor, IconSize, Ink, Lead, Look, Role};
use iced::widget::{column, container, row, Space};
use iced::{Alignment, Color, Element, Length, Padding};

/// The View menu's width.
pub(in crate::view) const WIDTH: f32 = 260.0;
/// The Layouts popover's width.
const LAYOUTS_WIDTH: f32 = 460.0;
/// The drawing of a grid style, and the height of the card that holds it.
const SKETCH: (f32, f32) = (30.0, 22.0);
const OPTION_HEIGHT: f32 = 50.0;

fn counts(app: &App) -> String {
    let sessions = sidebar::sessions(app);
    let of = |state: State| sessions.iter().filter(|s| s.state == state).count();
    let total = sessions.len();
    let needs = of(State::Needs);
    let mut parts = vec![format!(
        "{total} {}",
        if total == 1 { "session" } else { "sessions" }
    )];
    for (count, word) in [
        (of(State::Working), "working"),
        (needs, if needs == 1 { "needs you" } else { "need you" }),
        (of(State::Done), "to review"),
        (of(State::Idle), "idle"),
    ] {
        if count > 0 {
            parts.push(format!("{count} {word}"));
        }
    }
    parts.join(" · ")
}

fn text_size<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let size = app.settings.font_size;
    let step = |icon, tip: &'static str, to: f32| {
        ui::icon_btn(
            look,
            icon,
            tip,
            IconSize::Sm,
            false,
            Some(Msg::FontSize(to)),
        )
    };
    row![
        ui::line(look, Role::Label, Ink::Text, "Text size"),
        Space::new().width(Length::Fill),
        step(icons::MINUS, "Smaller text in every pane", size - 1.0),
        ui::line(look, Role::Secondary, Ink::Text2, format!("{size:.0}px")),
        step(icons::PLUS, "Larger text in every pane", size + 1.0),
    ]
    .spacing(SP2)
    .padding(Padding::from([0.0, SP3]))
    .align_y(Alignment::Center)
    .into()
}

/// What the View menu lists (the logo's menu lists the same).
pub(in crate::view) fn view_items<'a>(app: &'a App, look: &Look) -> Vec<Element<'a, Msg>> {
    let counts =
        container(ui::tc(look, Role::Caption, Ink::Text3, counts(app)).width(Length::Fill))
            .padding(Padding::from([SP2, SP3]));
    let prefs = &app.settings.sessions;
    vec![
        counts.into(),
        ui::menu_item(
            look,
            Lead::Icon(icons::LAYOUT),
            "Layouts…",
            Some(prefs.grid_style.label().to_string()),
            false,
            Some(send(SessionsMsg::Layouts)),
        ),
        ui::menu_item(
            look,
            Lead::Icon(icons::DIM),
            "Dim other sessions",
            Some(if prefs.dim_others { "On" } else { "Off" }.to_string()),
            false,
            Some(send(SessionsMsg::Dim)),
        ),
        ui::menu_item(
            look,
            Lead::Icon(icons::NAV_VIEWS),
            "Mini window",
            crate::commands::shortcut_for(app, "view.mini"),
            app.mini_window.is_some(),
            Some(Msg::ToggleMini),
        ),
        ui::menu_separator(look),
        text_size(app, look),
    ]
}

/// A tiny drawing of a grid style: in Calm focus the first of three cells is the large one.
fn sketch<'a>(look: &Look, style: GridStyle, chosen: bool) -> Element<'a, Msg> {
    let (first, rest) = match (chosen, style) {
        (false, _) => (look.line_strong, look.line_strong),
        (true, GridStyle::Focus) => (look.p.accent, ui::look::alpha(look.p.accent, 38.0)),
        (true, GridStyle::Tiles) => (
            ui::look::alpha(look.p.accent, 70.0),
            ui::look::alpha(look.p.accent, 70.0),
        ),
    };
    let cell = |color: Color| {
        ui::sessions::block(Space::new(), color, R_MICRO)
            .width(Length::Fill)
            .height(Length::Fill)
    };
    let cells: Element<'a, Msg> = match style {
        GridStyle::Focus => row![
            cell(first).width(Length::FillPortion(3)),
            column![cell(rest), cell(rest)]
                .spacing(2)
                .width(Length::FillPortion(2)),
        ]
        .spacing(2)
        .into(),
        GridStyle::Tiles => row![cell(first), cell(rest), cell(rest)].spacing(2).into(),
    };
    container(cells)
        .width(Length::Fixed(SKETCH.0))
        .height(Length::Fixed(SKETCH.1))
        .into()
}

fn option<'a>(look: &Look, app: &App, style: GridStyle, hint: &'static str) -> Element<'a, Msg> {
    let chosen = app.settings.sessions.grid_style == style;
    let words = column![
        ui::line(look, Role::Label, Ink::Text, style.label()),
        ui::tc(look, Role::Caption, Ink::Text3, hint).width(Length::Fill),
    ]
    .spacing(2)
    .width(Length::Fill);
    let face = row![sketch(look, style, chosen), words]
        .spacing(SP3)
        .align_y(Alignment::Center)
        .height(Length::Fixed(OPTION_HEIGHT));
    let press = Some(send(SessionsMsg::Style(style)));
    ui::start_kit::choice_card(look, face, chosen, false, press).into()
}

fn layouts<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let prefs = &app.settings.sessions;
    let options = row![
        option(
            look,
            app,
            GridStyle::Focus,
            "One large session, the rest beside it"
        ),
        option(look, app, GridStyle::Tiles, "Every session the same size"),
    ]
    .spacing(SP2);
    let mut items = vec![
        ui::menu_group(look, "Sessions grid"),
        container(options).padding(Padding::from([0.0, SP2])).into(),
    ];
    if prefs.grid_style == GridStyle::Focus {
        let on = prefs.focus_moves_selected;
        let hint = if on {
            "On: the session you select becomes the large one."
        } else {
            "Off: the large session stays put. Selecting a side session just focuses it there."
        };
        let words = column![
            ui::line(
                look,
                Role::Label,
                Ink::Text,
                "Move the session I pick to the large spot"
            ),
            ui::tc(look, Role::Caption, Ink::Text3, hint).width(Length::Fill),
        ]
        .spacing(2)
        .width(Length::Fill);
        let switch = ui::switch::switch(look, on, |_| send(SessionsMsg::FocusMoves));
        let line = row![words, switch].spacing(SP3).align_y(Alignment::Center);
        items.push(container(line).padding(Padding::from([SP2, SP3])).into());
    }
    let close = send(SessionsMsg::Layouts);
    items.insert(0, crate::view::layouts::popover_head(app, look, close));
    items.extend(crate::view::layouts::saved_section(app, look));
    ui::menu(look, LAYOUTS_WIDTH, items)
}

/// The popups and dialogs of the Sessions layouts that are open now.
pub(in crate::view) fn overlays<'a>(app: &'a App, p: Palette) -> Vec<Element<'a, Msg>> {
    let look = Look::new(p);
    let mut layers = Vec::new();
    if app.sessions.layouts_open {
        layers.push(ui::popup_layer(
            layouts(app, &look),
            crate::view::menus::bar_end(app),
            send(SessionsMsg::Layouts),
        ));
    }
    if app.sessions.more_tabs && crate::app::sessions::single(app.layout) {
        let rows = super::strip::more_list(app, &look);
        let height = (rows.len() as f32 * ui::tokens::H_LG).min(360.0);
        let list = container(ui::scroll(&look, column(rows))).height(Length::Fixed(height));
        layers.push(ui::popup_layer(
            ui::menu(&look, 300.0, vec![list.into()]),
            Anchor::At(app.sidebar_width() + SP4, app.top_height() + 44.0),
            send(SessionsMsg::MoreTabs),
        ));
    }
    if !app.sessions.closing.is_empty() {
        let names: Vec<String> = app
            .sessions
            .closing
            .iter()
            .filter_map(|id| {
                app.panes
                    .iter()
                    .find(|p| p.snapshot.session.0 == *id)
                    .map(|p| p.name.clone())
            })
            .collect();
        // One session is named on the button too.
        let dialog = match names.as_slice() {
            [name] => ui::confirm(
                &look,
                ui::Verb::Close,
                "reviewed session",
                name,
                "will be closed, and anything still running in it stops.",
                send(SessionsMsg::ConfirmClose),
                send(SessionsMsg::KeepOpen),
            ),
            _ => ui::confirm_many(
                &look,
                ui::Verb::Close,
                "reviewed sessions",
                &names,
                send(SessionsMsg::ConfirmClose),
                send(SessionsMsg::KeepOpen),
            ),
        };
        layers.push(ui::dialog_layer(&look, dialog));
    }
    layers
}
