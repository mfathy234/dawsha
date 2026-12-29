//! The model picker of the message box: every agent's models and this PC's in one list, and the effort beside it.

use super::top_bar::limits;
use crate::app::{App, ComposeMsg, Msg, SwitchMsg, PICKER_SEARCH};
use crate::chat_compose::{limit_of, ChatMenu};
use crate::model_list::{kind_of, maker_name, maker_of, same_model, short_name, shown, Picker};
use crate::pane::Kind;
use crate::ui::tokens::{ICON_XL, SP1, SP2};
use crate::ui::{self, icons, IconSize, Ink, Lead, Look, Role};
use dawsha_models::{Catalog, Maker, Model};
use iced::alignment::Alignment;
use iced::widget::{column, container, row, Column, Id, Space};
use iced::{Element, Length};

const WIDTH: f32 = 380.0;
pub(super) const LIST_HEIGHT: f32 = 340.0;
const EFFORT_WIDTH: f32 = 180.0;
const MAKERS: [Maker; 4] = [
    Maker::Claude,
    Maker::Codex,
    Maker::Antigravity,
    Maker::Local,
];

/// A maker's letter mark.
pub(super) fn mark<'a>(app: &App, look: &Look, maker: Maker) -> Element<'a, Msg> {
    let (letter, bg, fg) = crate::theme::maker_mark(maker, app.settings.theme);
    ui::mark(look, letter, bg, fg, ICON_XL)
}

/// The Claude account the open chat runs on by itself; None for the main one.
fn chat_account(app: &App) -> Option<&str> {
    let session = app.chat.active_session()?;
    let mut panes = app.panes.iter();
    let pane = panes.find(|pane| pane.snapshot.session == session)?;
    pane.account.as_deref()
}

/// The share of a maker's limit that is left on the open chat's account, when anything reports it.
pub(super) fn left_of(app: &App, maker: Maker) -> Option<u8> {
    if maker == Maker::Local {
        return None;
    }
    let usage = limits::usage_on(app, chat_account(app))
        .into_iter()
        .find(|usage| usage.agent == kind_of(maker))?;
    let used = usage.windows.iter().map(|window| window.percent).max()?;
    Some(100u8.saturating_sub(used))
}

/// Whether a maker can take a message now.
pub(super) fn has_room(app: &App, maker: Maker) -> bool {
    if maker == Maker::Local {
        return true;
    }
    let now = chrono::Utc::now().timestamp_millis();
    let account = chat_account(app);
    let stopped = app
        .panes
        .iter()
        .filter(|pane| maker_of(pane.kind, pane.local) == maker)
        .filter(|pane| pane.kind != Kind::Claude || pane.account.as_deref() == account)
        .filter_map(|pane| pane.agent_session.as_ref())
        .any(|id| limit_of(app.live.statuses.get(id), now).is_some());
    !stopped && left_of(app, maker) != Some(0)
}

pub(super) fn left_words(app: &App, maker: Maker) -> Option<String> {
    match maker {
        Maker::Local => Some("No limit".into()),
        _ => left_of(app, maker).map(|left| format!("{left}% left")),
    }
}

/// The models under their makers, with why a maker has none; `chosen` is lit.
pub(super) fn list<'a>(
    app: &'a App,
    look: &Look,
    catalog: &Catalog,
    state: &Picker,
    preview: Option<Maker>,
    height: f32,
    choose: impl Fn(Model) -> Msg,
) -> Element<'a, Msg> {
    let models = shown(catalog, &state.query);
    let mut rows = Column::new().spacing(1);
    let mut at = 0;
    let mut pushed = 0;
    let mut lit_child = None;
    for maker in MAKERS {
        let own: Vec<&Model> = models.iter().filter(|model| model.maker == maker).collect();
        let problem = catalog
            .problems
            .iter()
            .find(|(of, _)| *of == maker && state.query.trim().is_empty());
        if own.is_empty() && problem.is_none() {
            continue;
        }
        rows = rows.push(ui::menu_group(look, maker_name(maker)));
        pushed += 1;
        for model in own {
            let lit = at == state.selected;
            at += 1;
            let mut face = row![
                mark(app, look, maker),
                ui::t(look, Role::Label, ui::isolate(&model.name)),
                container(ui::fit_line(
                    look,
                    Role::Secondary,
                    Ink::Text3,
                    model.hint.clone()
                ))
                .width(Length::Fill),
            ]
            .spacing(SP2)
            .align_y(Alignment::Center);
            if let Some(left) = left_words(app, maker) {
                face = face.push(ui::tc(look, Role::Caption, Ink::Text3, left));
            }
            let pick = ui::press_row_calm(look, face, lit, choose(model.clone()));
            let item = match preview.filter(|current| lit && *current != maker) {
                Some(_) => row![
                    pick,
                    ui::icon_btn(
                        look,
                        icons::EYE,
                        "Preview what it gets",
                        IconSize::Sm,
                        false,
                        Some(Msg::Compose(ComposeMsg::Preview(model.clone()))),
                    )
                ]
                .align_y(Alignment::Center)
                .into(),
                None => pick,
            };
            if lit {
                lit_child = Some(pushed);
            }
            rows = rows.push(item);
            pushed += 1;
        }
        if let Some((_, why)) = problem {
            let line = ui::tc(look, Role::Secondary, Ink::Text3, why.clone());
            rows = rows.push(container(line).padding([SP1, SP2]));
            pushed += 1;
        }
    }
    if at == 0 {
        let words = if app.models.loading {
            "Looking for models…"
        } else {
            "No model matches."
        };
        rows = rows.push(container(ui::tc(look, Role::Secondary, Ink::Text3, words)).padding(SP2));
    }
    let lit = ui::slide::Mark::Row {
        fill: look.press,
        inset: 0.0,
        radius: ui::tokens::R_TILE,
    };
    let rows = ui::slide::glide(rows, lit_child, state.selected, lit);
    ui::scroll_fit(look, rows, height)
}

/// The button with the chosen model, the list it opens and the effort beside it.
pub(super) fn buttons<'a>(app: &'a App, look: &Look) -> Vec<Element<'a, Msg>> {
    if app.chat.active_session().is_none() {
        return Vec::new();
    }
    let chosen = crate::app::chosen_model(app);
    let model = &chosen.model;
    let face = row![
        mark(app, look, model.maker),
        ui::t(look, Role::Label, ui::isolate(&short_name(model))),
        ui::icon(icons::CHEVRON_DOWN, look.p.text3),
    ]
    .spacing(SP2)
    .align_y(Alignment::Center);
    let button = ui::content_button(
        look,
        ui::Kind::Ghost,
        container(face).padding([0.0, SP1]),
        Msg::Compose(ComposeMsg::Menu(Some(ChatMenu::Model))),
    );
    let menu = app.chat.picker.as_ref().map(|state| {
        let search = ui::field(look, "Find a model", state.query.clone())
            .search()
            .id(Id::new(PICKER_SEARCH))
            .on_input(|query| Msg::Compose(ComposeMsg::Search(query)))
            .on_submit(Msg::Compose(ComposeMsg::PickerEnter));
        let current = app
            .chat
            .active_session()
            .map(|session| crate::app::current_model(app, session).model.maker);
        let list = list(
            app,
            look,
            &app.models.now(),
            state,
            current,
            LIST_HEIGHT,
            |model| Msg::Switch(SwitchMsg::Choose(model)),
        );
        ui::menu(look, WIDTH, vec![column![search, list].spacing(SP1).into()])
    });
    let mut out = vec![ui::anchored_start(
        button,
        menu,
        Msg::Compose(ComposeMsg::Menu(None)),
    )];
    if let Some(effort) = effort_button(app, look, &chosen) {
        out.push(effort);
    }
    out
}

fn effort_button<'a>(
    app: &'a App,
    look: &Look,
    chosen: &crate::model_list::Choice,
) -> Option<Element<'a, Msg>> {
    let listed = app.models.now();
    let efforts = listed
        .models
        .iter()
        .find(|model| same_model(model, &chosen.model) && !chosen.model.id.is_empty())
        .map(|model| model.efforts.clone())
        .filter(|efforts| !efforts.is_empty())?;
    let words = match &chosen.effort {
        Some(effort) => format!("Effort: {effort}"),
        None => "Effort".to_string(),
    };
    let button = ui::btn(look, ui::Kind::Ghost, words)
        .size(ui::Size::Sm)
        .trailing(icons::CHEVRON_DOWN)
        .on_press(Msg::Compose(ComposeMsg::Menu(Some(ChatMenu::Effort))));
    let menu = (app.chat.compose.menu == Some(ChatMenu::Effort)).then(|| {
        let items = efforts
            .into_iter()
            .map(|level| {
                let on = chosen.effort.as_ref() == Some(&level);
                ui::menu_item(
                    look,
                    Lead::None,
                    level.clone(),
                    None,
                    on,
                    Some(Msg::Switch(SwitchMsg::Effort(level))),
                )
            })
            .collect();
        ui::menu(look, EFFORT_WIDTH, items)
    });
    Some(ui::anchored_start(
        button,
        menu,
        Msg::Compose(ComposeMsg::Menu(None)),
    ))
}

/// What is left of the chosen model's limit, at the end of the box's bar.
pub(super) fn left<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    app.chat.active_session()?;
    let maker = crate::app::chosen_model(app).model.maker;
    let words = left_words(app, maker).filter(|_| maker != Maker::Local)?;
    Some(
        row![Space::new(), ui::tc(look, Role::Caption, Ink::Text3, words)]
            .spacing(SP1)
            .into(),
    )
}
