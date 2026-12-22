//! The Mini window: every session with its status chip, and Pip's face. Clicking a row opens that
//! session in the main window.

use crate::app::{App, Msg};
use crate::mini::{self, Pill, Row};
use crate::settings::Theme;
use crate::theme::palette;
use crate::ui::{self, Ink, Lead, Look, Role, Tone};
use iced::widget::{column, row, Column};
use iced::{Element, Length};

use super::companion::{pip, pip_for};
use super::home_marks::agent_mark;

/// Pip's size in the Mini window's header, in pixels.
const PIP_SIZE: f32 = 36.0;

/// The Mini window's contents.
pub(super) fn mini_window(app: &App) -> Element<'_, Msg> {
    let p = palette(app.settings.theme, app.settings.accent);
    let look = Look::new(p);
    let rows = mini::visible_rows(&app.panes, &app.settings.mini_hidden)
        .into_iter()
        .filter(|row| {
            app.settings.mini_idle_open || matches!(row.pill, Pill::NeedsYou | Pill::Working)
        })
        .collect::<Vec<_>>();
    let hidden = app
        .panes
        .iter()
        .filter(|pane| app.settings.mini_hidden.contains(&pane.snapshot.session.0))
        .count();
    let summary = mini::summary(&rows);
    let mut list: Column<'static, Msg> = Column::new().spacing(2);
    if rows.is_empty() {
        list = list.push(ui::empty_line(&look, "No sessions running"));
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
            &look,
            row,
            row_details(todo, plan),
            prompt,
            session_id,
            app.settings.theme,
            app.settings.mini_compact,
        ));
        if let Some(session_id) = session_id {
            if app.mini_composer == Some(dawsha_core::ids::SessionId(session_id)) {
                list = list.push(message_composer(
                    &look,
                    dawsha_core::ids::SessionId(session_id),
                    app.mini_draft.clone(),
                ));
            }
        }
    }
    let mut header = row![column![
        ui::t(&look, Role::SectionTitle, "Dawsha"),
        ui::tc(&look, Role::Caption, Ink::Text3, summary)
    ]
    .width(Length::Fill)]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    if app.settings.companion {
        header = header.push(pip(pip_for(app, std::time::Instant::now()), PIP_SIZE));
    }
    if hidden > 0 {
        header = header.push(
            ui::btn(&look, ui::Kind::Default, format!("Show hidden ({hidden})"))
                .size(ui::Size::Sm)
                .on_press(Msg::MiniUnhide),
        );
    }
    let controls = row![
        ui::btn(
            &look,
            ui::Kind::Default,
            if app.settings.mini_folded {
                "Open"
            } else {
                "Fold"
            }
        )
        .size(ui::Size::Sm)
        .on_press(Msg::MiniToggleFold),
        ui::btn(
            &look,
            ui::Kind::Default,
            if app.settings.mini_compact {
                "Detailed rows"
            } else {
                "Compact rows"
            }
        )
        .size(ui::Size::Sm)
        .on_press(Msg::MiniToggleCompact),
        ui::btn(
            &look,
            ui::Kind::Default,
            if app.settings.mini_idle_open {
                "Hide idle"
            } else {
                "Show idle"
            }
        )
        .size(ui::Size::Sm)
        .on_press(Msg::MiniToggleIdle),
        ui::btn(&look, ui::Kind::Primary, "New session")
            .size(ui::Size::Sm)
            .on_press(Msg::MiniNew),
        ui::btn(
            &look,
            ui::Kind::Default,
            if app.settings.notification_sound {
                "Sound on"
            } else {
                "Sound off"
            },
        )
        .size(ui::Size::Sm)
        .on_press(Msg::MiniToggleSound),
    ]
    .spacing(ui::tokens::SP1)
    .wrap();
    let content = if app.settings.mini_folded {
        column![header, controls]
    } else {
        column![header, controls, ui::scroll(&look, list)]
    };
    ui::region(p.chrome, content.spacing(ui::tokens::SP3))
        .padding(ui::tokens::SP3)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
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
        let actions = match session_id.filter(|_| session.kind.agent().is_some()) {
            Some(session_id) => row![
                ui::btn(look, ui::Kind::Default, "Review")
                    .size(ui::Size::Sm)
                    .on_press(Msg::MiniReview(dawsha_core::ids::SessionId(session_id))),
                ui::btn(look, ui::Kind::Default, "Message")
                    .size(ui::Size::Sm)
                    .on_press_maybe(
                        (session.pill != Pill::Ended)
                            .then_some(Msg::MiniCompose(dawsha_core::ids::SessionId(session_id),))
                    ),
                ui::btn(look, ui::Kind::Default, "Switch agent")
                    .size(ui::Size::Sm)
                    .on_press_maybe(
                        (session.pill != Pill::Ended).then_some(Msg::MiniSwitchAgent(
                            dawsha_core::ids::SessionId(session_id),
                        )),
                    ),
                hide
            ]
            .spacing(ui::tokens::SP1)
            .wrap(),
            None => row![hide].spacing(ui::tokens::SP1).wrap(),
        };
        row = row.trailing(actions);
    }
    row = row.on_press(Msg::MiniFocus(session.pane));
    if !compact {
        if let Some(details) = details {
            row = row.secondary(details);
        }
    }
    row.into()
}

fn message_composer(
    look: &Look,
    session: dawsha_core::ids::SessionId,
    draft: String,
) -> Element<'static, Msg> {
    let input = ui::field(look, "Message this session", draft.clone())
        .on_input(Msg::MiniDraft)
        .on_submit(Msg::MiniSend);
    let controls = row![
        input,
        ui::btn(look, ui::Kind::Primary, "Send")
            .on_press_maybe((!draft.trim().is_empty()).then_some(Msg::MiniSend)),
        ui::btn(look, ui::Kind::Default, "Cancel").on_press(Msg::MiniCompose(session)),
    ]
    .spacing(ui::tokens::SP2)
    .wrap();
    ui::card(look, controls).into()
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
