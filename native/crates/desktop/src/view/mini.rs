//! The Mini window: every session with its status chip, and Pip's face. Clicking a row shows that
//! session's detail; Open in Dawsha goes to it in the main window.

use crate::app::{App, Msg};
use crate::mini::{self, Pill, Row};
use crate::settings::Theme;
use crate::ui::{self, Ink, Lead, Look, Role, Tone};
use dawsha_core::ids::SessionId;
use iced::widget::{column, row, Column, Space};
use iced::{Element, Length};

use super::companion::{pip, pip_for};
use super::home_marks::agent_mark;
use super::mini_detail::{composer, detail};
use super::mini_start::start_form;

/// Pip's size in the Mini window's header, in pixels.
const PIP_SIZE: f32 = 28.0;
/// How many other sessions the detail header offers.
const TILES_MAX: usize = 4;
/// Where a row's title starts, so Review lines up under it.
const REVIEW_INSET: f32 = 40.0;

/// The Mini window's contents: the list of sessions, one session's detail, or the New session form.
pub fn mini_window(app: &App) -> Element<'_, Msg> {
    let p = crate::theme::palette_of(&app.settings);
    let look = Look::new(p);
    let rows = mini::visible_rows(&app.panes, &app.mini_hidden)
        .into_iter()
        .filter(|row| {
            app.settings.mini_idle_open || matches!(row.pill, Pill::NeedsYou | Pill::Working)
        })
        .collect::<Vec<_>>();
    let hidden = app
        .panes
        .iter()
        .filter(|pane| app.mini_hidden.contains(&pane.snapshot.session.0))
        .count();
    let selected = app.mini.selected.filter(|session| {
        app.panes
            .iter()
            .any(|pane| pane.snapshot.session == *session)
    });
    let header = header(app, &look, &rows, selected);
    let content = if app.settings.mini_folded {
        column![header]
    } else if let Some(form) = &app.mini.start {
        column![header, ui::scroll(&look, start_form(app, &look, form))]
    } else if let Some(session) = selected {
        column![
            header,
            ui::scroll(&look, detail(app, &look, session)),
            composer(app, &look, session)
        ]
    } else {
        column![
            header,
            ui::scroll(&look, session_list(app, &look, rows, hidden))
        ]
    };
    let content = ui::region(p.chrome, content.spacing(ui::tokens::SP3))
        .padding(ui::tokens::SP3)
        .width(Length::Fill)
        .height(Length::Fill);
    if app.show_mini_menu {
        return iced::widget::stack![content, options(app, &look, hidden)].into();
    }
    content.into()
}

/// The one-line header of whichever page shows.
fn header(
    app: &App,
    look: &Look,
    rows: &[Row],
    selected: Option<SessionId>,
) -> Element<'static, Msg> {
    let icon = |icon, tip: &'static str, on: bool, message: Msg| {
        ui::icon_btn(look, icon, tip, ui::IconSize::Sm, on, Some(message))
    };
    let mut line = row![]
        .spacing(ui::tokens::SP1)
        .align_y(iced::Alignment::Center);
    let in_form = app.mini.start.is_some();
    if in_form || selected.is_some() {
        line = line.push(icon(
            ui::icons::CHEVRON_LEFT,
            "Back to all sessions",
            false,
            Msg::MiniSelect(None),
        ));
        if in_form {
            line = line.push(ui::t(look, Role::SectionTitle, "New session"));
        }
    } else {
        line = line.push(ui::t(look, Role::SectionTitle, "Sessions"));
        line = line.push(ui::counter(look, Tone::Muted, rows.len().to_string()));
        let needs = rows.iter().filter(|row| row.pill == Pill::NeedsYou).count();
        if needs > 0 {
            line = line.push(
                ui::chip(look, Tone::Needs, format!("{needs} needs you")).size(ui::ChipSize::Sm),
            );
        }
    }
    if app.settings.companion {
        line = line.push(pip(pip_for(app, std::time::Instant::now()), PIP_SIZE));
    }
    if selected.is_some() {
        for row in rows
            .iter()
            .filter(|row| {
                app.panes
                    .get(row.pane)
                    .is_some_and(|pane| Some(pane.snapshot.session) != selected)
            })
            .take(TILES_MAX)
        {
            let session = app.panes[row.pane].snapshot.session;
            line = line.push(ui::tip_on(
                look,
                iced::widget::mouse_area(agent_mark(look, row.kind, app.settings.theme))
                    .on_press(Msg::MiniSelect(Some(session)))
                    .interaction(iced::mouse::Interaction::Pointer),
                row.title.clone(),
            ));
        }
    }
    line = line.push(Space::new().width(Length::Fill));
    if let Some(pane) = selected.and_then(|session| {
        app.panes
            .iter()
            .position(|pane| pane.snapshot.session == session)
    }) {
        line = line.push(icon(
            ui::icons::PANEL_RIGHT,
            "Open in Dawsha",
            false,
            Msg::MiniFocus(pane),
        ));
    } else if !in_form {
        line = line.push(icon(
            ui::icons::PLUS,
            "Start a session",
            false,
            Msg::MiniNew,
        ));
    }
    line = line.push(icon(
        ui::icons::BELL,
        if app.settings.notification_sound {
            "Sound on"
        } else {
            "Sound off"
        },
        app.settings.notification_sound,
        Msg::MiniToggleSound,
    ));
    if selected.is_none() && !in_form {
        line = line.push(icon(
            ui::icons::MORE,
            "Window options",
            app.show_mini_menu,
            Msg::MiniToggleMenu,
        ));
    }
    let folded = app.settings.mini_folded;
    line.push(icon(
        if folded {
            ui::icons::CHEVRON_DOWN
        } else {
            ui::icons::CHEVRON_UP
        },
        if folded { "Unfold" } else { "Fold" },
        false,
        Msg::MiniToggleFold,
    ))
    .push(icon(
        ui::icons::CLOSE,
        "Close mini window",
        false,
        Msg::ToggleMini,
    ))
    .into()
}

fn options(app: &App, look: &Look, hidden: usize) -> Element<'static, Msg> {
    ui::popup_layer(
        ui::menu(
            look,
            220.0,
            vec![
                ui::menu_group(look, "Window options"),
                ui::menu_item(
                    look,
                    ui::Lead::None,
                    "Compact view",
                    None,
                    app.settings.mini_compact,
                    Some(Msg::MiniToggleCompact),
                ),
                ui::menu_item(
                    look,
                    ui::Lead::None,
                    "Show idle sessions",
                    None,
                    app.settings.mini_idle_open,
                    Some(Msg::MiniToggleIdle),
                ),
                ui::menu_item(
                    look,
                    ui::Lead::None,
                    format!("Show {hidden} hidden sessions"),
                    None,
                    false,
                    (hidden > 0).then_some(Msg::MiniUnhide),
                ),
            ],
        ),
        ui::Anchor::TopEnd(ui::tokens::SP2),
        Msg::MiniToggleMenu,
    )
}

fn session_list(app: &App, look: &Look, rows: Vec<Row>, hidden: usize) -> Element<'static, Msg> {
    let mut list: Column<'static, Msg> = Column::new().spacing(2);
    if rows.is_empty() {
        list = list.push(ui::empty_line(look, "No sessions open")).push(
            ui::btn(look, ui::Kind::Primary, "New session")
                .icon(ui::icons::PLUS)
                .on_press(Msg::MiniNew),
        );
    }
    for row in rows {
        let pane = app.panes.get(row.pane);
        let todo = pane.and_then(|pane| app.todo_feed.get(&pane.snapshot.session));
        let plan = pane
            .and_then(|pane| app.todo_plans.get(&pane.snapshot.session))
            .map(Vec::as_slice);
        let prompt = pane.and_then(mini::permission_prompt);
        let session_id = pane.map(|pane| pane.snapshot.session.0);
        list = list.push(session_row(
            look,
            row,
            row_details(todo, plan),
            prompt,
            session_id,
            app.settings.theme,
            app.settings.mini_compact,
        ));
    }
    if hidden > 0 {
        list = list.push(
            row![
                ui::tc(look, Role::Caption, Ink::Text3, format!("{hidden} hidden")),
                ui::btn(look, ui::Kind::Ghost, "Show")
                    .size(ui::Size::Sm)
                    .on_press(Msg::MiniUnhide),
            ]
            .spacing(ui::tokens::SP2)
            .align_y(iced::Alignment::Center),
        );
    }
    list.into()
}

fn session_row(
    look: &Look,
    session: Row,
    details: Option<String>,
    prompt: Option<String>,
    session_id: Option<u64>,
    theme: Theme,
    compact: bool,
) -> Element<'static, Msg> {
    let tone = match session.pill {
        Pill::NeedsYou => Tone::Needs,
        Pill::Working => Tone::Accent,
        Pill::Idle | Pill::Ended => Tone::Muted,
    };
    let mut row = ui::list_row(look, session.title.clone())
        .light()
        .lead(Lead::Element(agent_mark(look, session.kind, theme)))
        .trailing(ui::chip(look, tone, session.pill.label()).size(ui::ChipSize::Sm));
    if let (Some(prompt), Some(session_id)) = (prompt, session_id) {
        let answers = row![
            ui::btn(look, ui::Kind::Primary, "Allow")
                .size(ui::Size::Sm)
                .on_press(Msg::NotifyActivated(crate::notify_toast::Activation {
                    session: session_id,
                    answer: Some(true),
                    prompt: Some(prompt.clone()),
                })),
            ui::btn(look, ui::Kind::Default, "Deny")
                .size(ui::Size::Sm)
                .on_press(Msg::NotifyActivated(crate::notify_toast::Activation {
                    session: session_id,
                    answer: Some(false),
                    prompt: Some(prompt),
                })),
        ]
        .spacing(ui::tokens::SP1)
        .wrap();
        row = row.trailing(answers);
    } else if session.pill != Pill::NeedsYou {
        let hide = ui::icon_btn(
            look,
            ui::icons::MINUS,
            "Hide from Mini",
            ui::IconSize::Sm,
            false,
            Some(Msg::MiniHide(session.pane)),
        );
        let actions = row![
            ui::icon_btn(
                look,
                ui::icons::PANEL_RIGHT,
                "Open in Dawsha",
                ui::IconSize::Sm,
                false,
                Some(Msg::MiniFocus(session.pane))
            ),
            hide
        ]
        .spacing(ui::tokens::SP1)
        .wrap();
        row = row.trailing(actions);
    }
    if let Some(session_id) = session_id {
        row = row.on_press(Msg::MiniSelect(Some(SessionId(session_id))));
    }
    if !compact {
        if let Some(details) = details {
            row = row.secondary(details);
        }
    }
    let review =
        session_id.filter(|_| session.kind.agent().is_some() && session.pill != Pill::NeedsYou);
    let Some(session_id) = review else {
        return row.into();
    };
    column![
        row,
        iced::widget::container(
            ui::btn(look, ui::Kind::Default, "Review")
                .size(ui::Size::Sm)
                .on_press(Msg::MiniReview(SessionId(session_id)))
        )
        .padding(iced::Padding {
            left: REVIEW_INSET,
            ..iced::Padding::ZERO
        })
    ]
    .spacing(2)
    .into()
}

fn row_details(
    todo: Option<&dawsha_chat::todo::Progress>,
    plan: Option<&[crate::chat_log::PlanLine]>,
) -> Option<String> {
    let progress = todo.map(crate::app::todo_feed::progress_line);
    let plan = plan.filter(|plan| !plan.is_empty()).map(plan_lines);
    match (progress, plan) {
        (Some(progress), Some(plan)) => Some(format!("{progress}\n{plan}")),
        (Some(progress), None) => Some(progress),
        (None, Some(plan)) => Some(plan),
        (None, None) => None,
    }
}

fn plan_lines(plan: &[crate::chat_log::PlanLine]) -> String {
    plan.iter()
        .map(|step| {
            let marker = match step.status.as_str() {
                "completed" => "✓",
                "in_progress" => "•",
                _ => "○",
            };
            let label = if step.status == "in_progress" {
                step.active.as_deref().unwrap_or(&step.label)
            } else {
                &step.label
            };
            format!("{marker} {label}")
        })
        .collect::<Vec<_>>()
        .join("\n")
}
