//! The Orchestrator's page: the inbox, the runs as lines of steps, and what the night did.

mod broke;
mod inbox;
mod line;
mod night;
mod pictures;

pub(super) use pictures::layers;

use crate::app::factory::{FactoryMsg, Tab};
use crate::app::{App, Msg};
use crate::orch::words;
use crate::theme::{Palette, GAP};
use crate::ui::tokens::{SP2, SP3, SP6};
use crate::ui::{self, icons, Ink, Kind, Look, Role, Tone};
use dawsha_orchestrator::Run;
use iced::widget::{column, container, row, Row, Space};
use iced::{Alignment, Element, Length, Padding};

/// The head's height, and the side column's width.
const HEAD: f32 = 60.0;
const SIDE: f32 = 300.0;
/// Under this width the side column goes below the list.
const WIDE: f32 = 760.0;
const PROJECTS_MENU: f32 = 240.0;
/// The longest name on a run's pill.
const PILL_SHOWN: usize = 28;

fn send(message: FactoryMsg) -> Msg {
    Msg::Factory(message)
}

/// The room the page has across, inside its card.
fn room(app: &App) -> f32 {
    (app.sessions_room() - 2.0).max(1.0)
}

pub(in crate::view) fn page(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let off = !app.settings.orchestrator.enabled && app.orch_runs().is_empty();
    let body: Element<'_, Msg> = if off {
        turned_off(&look)
    } else {
        match app.factory.tab {
            Tab::Inbox => inbox::tab(app, &look),
            Tab::Running if app.factory.broke => broke::tab(app, &look),
            Tab::Running => line::tab(app, &look),
            Tab::Night => night::tab(app, &look),
        }
    };
    let content = column![head(app, &look, off), body].height(Length::Fill);
    container(ui::sessions::plain_card(&look, content))
        .padding(GAP)
        .height(Length::Fill)
        .into()
}

fn turned_off<'a>(look: &Look) -> Element<'a, Msg> {
    let on = ui::btn(look, Kind::Primary, "Turn it on").on_press(send(FactoryMsg::Enable));
    ui::empty_page(
        look,
        icons::NAV_ORCHESTRATOR,
        "The Orchestrator is off",
        "",
        vec![on.into()],
    )
}

fn head<'a>(app: &'a App, look: &Look, off: bool) -> Element<'a, Msg> {
    let title = ui::line(look, Role::PageTitle, Ink::Text, "Orchestrator");
    let mut head = row![title].align_y(Alignment::Center);
    if !off {
        head = head
            .push(Space::new().width(SP3))
            .push(tabs(app, look))
            .push(Space::new().width(Length::Fill))
            .push(crate::view::limit_switch::order_button(look))
            .push(Space::new().width(SP2))
            .push(start(app, look));
    }
    container(head)
        .height(Length::Fixed(HEAD))
        .padding(Padding::from([0.0, SP6]))
        .align_y(iced::alignment::Vertical::Center)
        .into()
}

fn tabs<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let on = app.factory.tab;
    let open = app.orch_runs().iter().filter(|run| run.is_open()).count();
    let tab = |name: &str, tab: Tab| ui::segment(name, on == tab, send(FactoryMsg::Tab(tab)));
    ui::segmented(
        look,
        ui::SegStyle::Quiet,
        false,
        vec![
            tab("Inbox", Tab::Inbox).count(app.inbox.items.len()),
            tab("Running", Tab::Running).count(open),
            tab("Last night", Tab::Night),
        ],
    )
}

/// "Start with a goal": straight to the dialog with one project, a list to choose from with several.
fn start<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let folders = app.settings.project_folders();
    let button = ui::btn(look, Kind::Default, "Start with a goal");
    match folders.as_slice() {
        [] => ui::tip_on(look, button, "Add a project first."),
        [only] => button
            .on_press(send(FactoryMsg::Start(only.clone())))
            .into(),
        _ => {
            let open = app.factory.start_menu;
            let anchor = button.on_press(send(FactoryMsg::StartMenu(!open)));
            let rows = folders
                .iter()
                .map(|folder| {
                    let name = crate::cli::project_name(app, folder);
                    let pick = send(FactoryMsg::Start(folder.clone()));
                    ui::note_menu_row(look, None, name, "", pick)
                })
                .collect();
            ui::dropdown(
                anchor,
                open.then(|| ui::dropdown_panel(look, PROJECTS_MENU, rows)),
                send(FactoryMsg::StartMenu(false)),
            )
        }
    }
}

/// The list and the side column beside it; below it when the page is narrow.
fn columns<'a>(
    app: &App,
    look: &Look,
    list: Vec<Element<'a, Msg>>,
    side: Vec<Element<'a, Msg>>,
) -> Element<'a, Msg> {
    let pad = Padding {
        top: 0.0,
        right: SP6,
        bottom: ui::tokens::SP4,
        left: SP6,
    };
    let stack = |parts: Vec<Element<'a, Msg>>| column(parts).spacing(SP3).width(Length::Fill);
    if room(app) < WIDE {
        let all = list.into_iter().chain(side).collect();
        return container(ui::scroll(look, stack(all)))
            .padding(pad)
            .height(Length::Fill)
            .into();
    }
    row![
        container(ui::scroll(look, stack(list))).width(Length::Fill),
        container(ui::scroll(look, stack(side))).width(Length::Fixed(SIDE)),
    ]
    .spacing(ui::tokens::SP4)
    .padding(pad)
    .height(Length::Fill)
    .into()
}

/// A card of the side column or the list: its title, then its parts 10 apart.
fn card<'a>(look: &Look, title: &str, parts: Vec<Element<'a, Msg>>) -> Element<'a, Msg> {
    let title = ui::tc(look, Role::SectionTitle, Ink::Text, title.to_owned());
    let mut body = column![title].spacing(10);
    for part in parts {
        body = body.push(part);
    }
    ui::factory::card(look, body).into()
}

/// The runs to choose from, when a tab has several.
fn run_pills<'a>(app: &App, look: &Look, runs: &[&Run], chosen: &str) -> Option<Element<'a, Msg>> {
    if runs.len() < 2 {
        return None;
    }
    let pills = runs.iter().take(words::MAX_LISTED).map(|run| {
        let name = format!(
            "{}: {}",
            crate::cli::project_name(app, &run.project),
            words::cut(&run.goal, PILL_SHOWN)
        );
        let tone = if run.id == chosen {
            Tone::Accent
        } else {
            Tone::Neutral
        };
        ui::chip(look, tone, name)
            .size(ui::ChipSize::Md)
            .on_press(send(FactoryMsg::Run(run.id.clone())))
            .into()
    });
    Some(
        container(Row::with_children(pills).spacing(SP2).wrap())
            .padding(Padding {
                top: 0.0,
                right: SP6,
                bottom: SP2,
                left: SP6,
            })
            .into(),
    )
}

/// What a tab says when it has nothing to show.
fn nothing<'a>(look: &Look, icon: icons::Icon, title: &str, sentence: &str) -> Element<'a, Msg> {
    ui::empty_page(
        look,
        icon,
        title.to_owned(),
        sentence.to_owned(),
        Vec::new(),
    )
}

/// A picture of a run, when the page holds it.
fn held(app: &App, run: &str, id: &str) -> Option<iced::widget::image::Handle> {
    match app.factory.pictures.get(&(run.to_owned(), id.to_owned())) {
        Some(crate::app::factory::Pic::Ready(handle)) => Some(handle.clone()),
        _ => None,
    }
}

/// Opens a picture large; none for an id Dawsha did not make.
fn open_picture(run: &str, id: &str, title: &str) -> Option<Msg> {
    dawsha_orchestrator::factory::is_picture(id).then(|| {
        send(FactoryMsg::Picture(Some((
            run.to_owned(),
            id.to_owned(),
            title.to_owned(),
        ))))
    })
}
