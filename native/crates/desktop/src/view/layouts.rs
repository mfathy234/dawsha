//! Layouts on screen: the saved list of the Layouts popover, the Settings card and the dialogs.

use crate::app::layouts::{Dialog, LayoutMsg, NAME_ID};
use crate::app::{snapshot_name, when, App, Msg};
use crate::layouts::{self, pane_count_text};
use crate::pane::Kind as Agent;
use crate::theme::{mark, Palette};
use crate::ui::dialog::shorten;
use crate::ui::tokens::{ICON_SM, ICON_XL, SP1, SP2, SP3};
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role, Size, Verb};
use dawsha_store::layout_snapshots::{describe_snapshot, LayoutSnapshot};
use iced::widget::{column, container, row, Space};
use iced::{Alignment, Element, Length, Padding};
use serde_json::Value;

const LIST_HEIGHT: f32 = 320.0;
const LIST_MIN: f32 = 120.0;
/// What the popover holds beside the saved list, with the top bar above it.
const POPOVER_REST: f32 = 400.0;

/// The tallest the saved list gets: a short window scrolls it instead of cutting the popover off.
fn saved_height(app: &App) -> f32 {
    (app.window.height - POPOVER_REST).clamp(LIST_MIN, LIST_HEIGHT)
}

fn send(message: LayoutMsg) -> Msg {
    Msg::Layouts(message)
}

fn small<'a>(look: &Look, kind: Kind, label: &str, message: Option<Msg>) -> Element<'a, Msg> {
    ui::btn(look, kind, label)
        .size(Size::Sm)
        .on_press_maybe(message)
        .into()
}

/// The agent and project of each pane of a layout.
fn slots<'a>(app: &App, look: &Look, layout: &Value) -> Element<'a, Msg> {
    let theme = app.settings.theme;
    let slots = layouts::entries(layout).into_iter().map(|entry| {
        let lead: Element<'a, Msg> = if entry.agent == Agent::Shell {
            ui::icon_sized(icons::TERMINAL, ICON_SM, look.p.text3)
        } else {
            let (letter, bg, fg) = mark(entry.agent, theme);
            ui::mark(look, letter, bg, fg, ICON_XL)
        };
        let project = app
            .settings
            .sidebar
            .projects
            .iter()
            .find(|p| p.id == entry.project)
            .map_or_else(|| "removed project".to_string(), |p| shorten(&p.name, 24));
        row![lead, ui::line(look, Role::Secondary, Ink::Text3, project)]
            .spacing(SP1)
            .align_y(Alignment::Center)
            .into()
    });
    row(slots.collect::<Vec<Element<'a, Msg>>>())
        .spacing(SP3)
        .wrap()
        .into()
}

fn saved_row<'a>(app: &App, look: &Look, layout: &Value) -> Element<'a, Msg> {
    let id = layouts::id(layout).to_string();
    let linked = app.link.is_some();
    let head = row![
        container(ui::fit_line(
            look,
            Role::Label,
            Ink::Text,
            layouts::name(layout).to_string()
        ))
        .width(Length::Fill),
        ui::line(
            look,
            Role::Caption,
            Ink::Text3,
            pane_count_text(layouts::pane_count(layout))
        ),
    ]
    .spacing(SP2)
    .align_y(Alignment::Center);
    let actions = row![
        small(
            look,
            Kind::Ghost,
            "Open",
            linked.then(|| send(LayoutMsg::Open(id.clone())))
        ),
        small(
            look,
            Kind::Ghost,
            "Rename",
            Some(send(LayoutMsg::Rename(id.clone())))
        ),
        small(
            look,
            Kind::Ghost,
            "Delete",
            Some(send(LayoutMsg::AskDelete(id)))
        ),
    ]
    .spacing(SP1);
    let main = column![head, slots(app, look, layout)]
        .spacing(SP1)
        .width(Length::Fill);
    ui::slab(
        look,
        row![main, actions].spacing(SP2).align_y(Alignment::Center),
    )
    .into()
}

/// The "Layouts" heading of the popover, with how many are saved and its close button.
pub(super) fn popover_head<'a>(app: &App, look: &Look, close: Msg) -> Element<'a, Msg> {
    row![
        ui::line(look, Role::CardTitle, Ink::Text, "Layouts"),
        ui::line(
            look,
            Role::Caption,
            Ink::Text3,
            format!("{} saved", app.settings.layouts.len())
        ),
        Space::new().width(Length::Fill),
        ui::icon_btn(
            look,
            icons::CLOSE,
            "Close",
            IconSize::Sm,
            false,
            Some(close)
        ),
    ]
    .spacing(SP2)
    .padding(Padding::ZERO.left(SP3))
    .align_y(Alignment::Center)
    .into()
}

/// The saved layouts and "Save current layout…", as the popover's lower half.
pub(super) fn saved_section<'a>(app: &App, look: &Look) -> Vec<Element<'a, Msg>> {
    let mut items = vec![
        ui::menu_separator(look),
        ui::menu_group(look, "Saved layouts"),
    ];
    let saved = &app.settings.layouts;
    if saved.is_empty() {
        let words = ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            "No layouts yet. Arrange your panes, then save them to bring the same setup back later.",
        )
        .width(Length::Fill);
        items.push(container(words).padding(Padding::from([SP2, SP3])).into());
    } else {
        let rows = column(saved.iter().map(|layout| saved_row(app, look, layout))).spacing(SP2);
        items.push(ui::scroll_fit(look, rows, saved_height(app)));
    }
    let can_save = app.panes.iter().any(|pane| !pane.ended());
    let save = small(
        look,
        Kind::Primary,
        "Save current layout…",
        can_save.then(|| send(LayoutMsg::Save)),
    );
    items.push(ui::menu_separator(look));
    let example = saved.first().map_or_else(
        || "morning".to_string(),
        |layout| layouts::slug(layouts::name(layout)),
    );
    let command = row![
        ui::line(look, Role::Secondary, Ink::Text3, "From a terminal:"),
        ui::fit_line(
            look,
            Role::MonoSm,
            Ink::Text2,
            format!("{} open {example}", crate::cli_path::COMMAND)
        ),
    ]
    .spacing(SP1)
    .align_y(Alignment::Center);
    let foot = column![save]
        .push((app.cli_on_path == Some(true)).then_some(command))
        .spacing(SP2);
    items.push(container(foot).padding(Padding::from([SP1, SP2])).into());
    items
}

fn earlier<'a>(app: &App, look: &Look, list: &[LayoutSnapshot]) -> Element<'a, Msg> {
    let linked = app.link.is_some();
    let rows = column(list.iter().enumerate().map(|(i, snapshot)| {
        let words = column![
            ui::line(
                look,
                Role::Label,
                Ink::Text,
                when(snapshot.at, "%-d %b %Y, %-I:%M %p")
            ),
            ui::fit_line(look, Role::Caption, Ink::Text3, describe_snapshot(snapshot)),
        ]
        .spacing(SP1)
        .width(Length::Fill);
        let restore = small(
            look,
            Kind::Default,
            "Restore",
            linked.then(|| send(LayoutMsg::Pick(i))),
        );
        ui::slab(
            look,
            row![words, restore].spacing(SP2).align_y(Alignment::Center),
        )
        .into()
    }))
    .spacing(SP2);
    let body = column![
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text2,
            "Choose a saved time. Its sessions open beside the ones open now.",
        ),
        ui::scroll_fit(look, rows, LIST_HEIGHT),
    ]
    .spacing(SP3);
    ui::dialog_frame(
        look,
        "Restore an earlier layout",
        body.into(),
        vec![ui::btn(look, Kind::Default, "Cancel")
            .on_press(send(LayoutMsg::Close))
            .into()],
    )
}

fn open_question<'a>(app: &App, look: &Look, layout: &Value) -> Element<'a, Msg> {
    let open = app.panes.iter().filter(|pane| !pane.ended()).count();
    let name = layouts::name(layout);
    let words = format!(
        "Opening “{name}” starts its sessions that are not open. The {} open now keep running.",
        pane_count_text(open)
    );
    ui::dialog_frame(
        look,
        "Open this layout?",
        ui::tc(look, Role::Body, Ink::Text2, words).into(),
        vec![
            ui::btn(look, Kind::Default, "Cancel")
                .on_press(send(LayoutMsg::Close))
                .into(),
            ui::btn(
                look,
                Kind::Primary,
                format!("Add “{}” alongside", shorten(name, 24)),
            )
            .on_press(send(LayoutMsg::Confirm))
            .into(),
        ],
    )
}

fn name_question<'a>(
    app: &App,
    look: &Look,
    target: Option<&str>,
    name: &str,
    error: Option<&String>,
    workspace: &Value,
) -> Element<'a, Msg> {
    let renamed = target.and_then(|id| {
        app.settings
            .layouts
            .iter()
            .find(|layout| layouts::id(layout) == id)
    });
    let (title, label, action) = match renamed {
        Some(layout) => (
            format!("Rename layout “{}”", shorten(layouts::name(layout), 28)),
            "New name",
            "Rename layout",
        ),
        None => (
            "Save current layout".to_string(),
            "Layout name",
            "Save layout",
        ),
    };
    let mut field = ui::field(look, "", name)
        .label(label)
        .id(iced::widget::Id::new(NAME_ID))
        .on_input(|text| send(LayoutMsg::Name(text)))
        .on_submit(send(LayoutMsg::SubmitName))
        .error(error.cloned());
    if renamed.is_none() {
        field = field.help(format!(
            "Saves {}: the project, agents and session ids in each slot. Opening it resumes the sessions that have an id.",
            pane_count_text(layouts::pane_count(workspace))
        ));
    }
    ui::dialog_frame(
        look,
        title,
        field.into(),
        vec![
            ui::btn(look, Kind::Default, "Cancel")
                .on_press(send(LayoutMsg::Close))
                .into(),
            ui::btn(look, Kind::Primary, action)
                .on_press(send(LayoutMsg::SubmitName))
                .into(),
        ],
    )
}

/// The open layout dialog, if any.
pub(super) fn dialog<'a>(app: &App, p: Palette) -> Option<Element<'a, Msg>> {
    let look = Look::new(p);
    let find = |id: &str| {
        app.settings
            .layouts
            .iter()
            .find(|layout| layouts::id(layout) == id)
    };
    let dialog = match app.layouts.dialog.as_ref()? {
        Dialog::Earlier(list) => earlier(app, &look, list),
        Dialog::Restore(snapshot) => ui::confirm(
            &look,
            Verb::Restore,
            "layout",
            &snapshot_name(snapshot.at),
            "opens its sessions that are not open now. The sessions open now keep running.",
            send(LayoutMsg::Confirm),
            send(LayoutMsg::Close),
        ),
        Dialog::Open(id) => open_question(app, &look, find(id)?),
        Dialog::Name {
            target,
            name,
            error,
            workspace,
        } => name_question(
            app,
            &look,
            target.as_deref(),
            name,
            error.as_ref(),
            workspace,
        ),
        Dialog::Delete(id) => {
            let layout = find(id)?;
            ui::confirm(
                &look,
                Verb::Delete,
                "layout",
                layouts::name(layout),
                &format!(
                    "with {} will be removed. Your sessions and projects are not affected.",
                    pane_count_text(layouts::pane_count(layout))
                ),
                send(LayoutMsg::Delete),
                send(LayoutMsg::Close),
            )
        }
    };
    Some(ui::dialog_layer(&look, dialog))
}
