//! The Releases tab: the header with the project, the headline and its one button, the five steps, then the notes
//! beside this release.

use super::work::{tabs, tabs_width};
use super::work_releases_cards as cards;
use crate::app::{App, Msg};
use crate::release_load::Unsupported;
use crate::release_ui::{headline, run_headline, ReleaseMsg as Rm, Standing};
use crate::ui::{self, Ink, Kind, Look, Role};
use dawsha_devops::release_run::Run;
use iced::alignment::Vertical;
use iced::widget::{column, container, responsive, row, Space};
use iced::{Element, Length, Padding};

const HEADER: f32 = 64.0;
const PICKER: f32 = 200.0;

pub(super) fn act(message: Rm) -> Msg {
    Msg::Releases(message)
}

pub(super) fn project_name(app: &App, folder: &str) -> String {
    app.settings
        .project_names
        .get(folder)
        .cloned()
        .unwrap_or_else(|| {
            folder
                .trim_end_matches(['\\', '/'])
                .rsplit(['\\', '/'])
                .next()
                .unwrap_or(folder)
                .to_string()
        })
}

fn picker(app: &App, look: &Look) -> Element<'static, Msg> {
    let choices: Vec<ui::Choice> = app
        .settings
        .project_folders()
        .into_iter()
        .map(|folder| {
            let name = project_name(app, &folder);
            let shown = ui::fit_width(&name, PICKER - 48.0, Role::Body, None);
            ui::Choice::new(folder, shown)
        })
        .collect();
    let chosen = app.releases.project.as_deref().unwrap_or("");
    let face = super::sidebar::picture(app, chosen, ui::tokens::H_XS);
    let select = ui::select_field(look, choices, chosen, PICKER, |id| act(Rm::Project(id)));
    let mut line = row![].spacing(ui::tokens::SP2).align_y(Vertical::Center);
    if let Some(face) = face {
        line = line.push(face);
    }
    line.push(select).into()
}

fn header<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let look = *look;
    responsive(move |size| {
        let title = ui::tc(&look, Role::PageTitle, Ink::Text, "Work");
        let need = tabs_width() + PICKER + 160.0;
        let line: Element<'_, Msg> = if size.width >= need {
            row![
                title,
                tabs(app, &look),
                Space::new().width(Length::Fill),
                picker(app, &look)
            ]
            .spacing(ui::tokens::SP4)
            .align_y(Vertical::Center)
            .height(Length::Fixed(HEADER))
            .into()
        } else {
            column![
                row![title, Space::new().width(Length::Fill), picker(app, &look)]
                    .align_y(Vertical::Center),
                tabs(app, &look)
            ]
            .spacing(ui::tokens::SP2)
            .padding(Padding::from([ui::tokens::SP3, 0.0]))
            .into()
        };
        container(line)
            .padding(Padding::from([0.0, ui::tokens::SP6]))
            .width(Length::Fill)
            .into()
    })
    .height(Length::Shrink)
    .into()
}

fn headline_block<'a>(
    look: &Look,
    words: (String, String),
    actions: Vec<Element<'a, Msg>>,
) -> Element<'a, Msg> {
    let text = column![
        ui::tc(look, Role::Display, Ink::Text, words.0),
        ui::tc(look, Role::Body, Ink::Text3, words.1),
    ]
    .width(Length::Fill);
    let mut line = row![text]
        .spacing(ui::tokens::SP6)
        .align_y(Vertical::Center);
    for action in actions {
        line = line.push(action);
    }
    line.into()
}

fn run_actions<'a>(app: &App, look: &Look, run: &Run) -> Vec<Element<'a, Msg>> {
    let press_btn = |kind, words: String, message: Option<Msg>| -> Element<'a, Msg> {
        ui::btn(look, kind, words).on_press_maybe(message).into()
    };
    if run.next().is_none() {
        let url = run.shipped.as_ref().map(|shipped| shipped.url.clone());
        let open = url
            .filter(|url| !url.is_empty())
            .map(|url| act(Rm::Open(url)));
        return vec![press_btn(
            Kind::Default,
            "Open the release page".into(),
            open,
        )];
    }
    if app.releases.is_active() {
        return vec![press_btn(Kind::Primary, "Releasing".into(), None)];
    }
    let discard = if run.merge_sha.is_none() && run.failed.is_some() {
        "Start again"
    } else {
        "Forget"
    };
    vec![
        press_btn(Kind::Ghost, discard.into(), Some(act(Rm::AskForget))),
        press_btn(Kind::Primary, "Try again".into(), Some(act(Rm::Press))),
    ]
}

fn page_actions<'a>(app: &App, look: &Look) -> Vec<Element<'a, Msg>> {
    let state = &app.releases;
    let press_btn = |kind, words: String, message: Option<Msg>| -> Element<'a, Msg> {
        ui::btn(look, kind, words).on_press_maybe(message).into()
    };
    match state.standing() {
        Standing::NoPull => Vec::new(),
        Standing::Failed => vec![press_btn(
            Kind::Primary,
            "Ask an agent to fix it".into(),
            Some(act(Rm::Fix)),
        )],
        Standing::Mismatch => {
            let version = state.version();
            let mut actions = Vec::new();
            if let Some((_, written)) = state.mismatch() {
                if state.versions().contains(&written) {
                    let words = format!("Use {written}");
                    actions.push(press_btn(
                        Kind::Ghost,
                        words,
                        Some(act(Rm::Version(written))),
                    ));
                }
            }
            let words = format!("Release {version} anyway");
            actions.push(press_btn(
                Kind::Default,
                words,
                Some(act(Rm::AcceptVersion)),
            ));
            actions
        }
        _ => {
            let ready = state.ready_run().map(|_| act(Rm::Press));
            vec![press_btn(
                Kind::Primary,
                format!("Release {}", state.version()),
                ready,
            )]
        }
    }
}

fn unsupported<'a>(look: &Look, why: &Unsupported) -> Element<'a, Msg> {
    let retry = ui::btn(look, Kind::Default, "Check again")
        .on_press(act(Rm::Refresh))
        .into();
    container(ui::empty_page(
        look,
        ui::icons::BRANCH,
        why.title,
        why.words.clone(),
        vec![retry],
    ))
    .height(Length::Fixed(380.0))
    .into()
}

fn body<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let state = &app.releases;
    let mut page = column![].spacing(ui::tokens::SP4);
    let run = state.run();
    match &state.read {
        _ if state.project.is_none() => {
            return ui::empty_line(look, "Add a project to release it.");
        }
        Some((folder, Err(why))) if Some(folder) == state.project.as_ref() && run.is_none() => {
            return unsupported(look, why);
        }
        _ => {}
    }
    if state.page().is_none() && run.is_none() {
        return ui::empty_line(look, "Reading the release…");
    }
    let top = match &run {
        Some(run) => headline_block(
            look,
            run_headline(run, state.is_active(), crate::services::now_millis()),
            run_actions(app, look, run),
        ),
        None => headline_block(look, headline(state), page_actions(app, look)),
    };
    page = page.push(top);
    if run.is_some() || state.page().is_some_and(|page| page.pull.is_some()) {
        page = page.push(cards::steps(app, look, run.as_ref()));
    }
    if run.is_none() && state.standing() == Standing::Failed {
        page = page.push(cards::failing(app, look));
    }
    if let Some(suggestion) = cards::suggestion(app, look) {
        page = page.push(suggestion);
    }
    page.push(cards::notes_and_release(app, look)).into()
}

pub(super) fn releases_view<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    column![
        header(app, look),
        ui::page(look, container(body(app, look)).max_width(1280.0)),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
