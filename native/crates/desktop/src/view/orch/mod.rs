//! The Orchestrator's screens and the pieces they share.

mod dialogs;
mod morning;
mod page;
mod setup;
mod task;
mod work;

pub(super) use dialogs::layers;
pub(super) use page::session_page;
pub(super) use work::tab_body;

use crate::app::{App, Msg};
use crate::model_list::{kind_of, short_name};
use crate::orch::words::{self, agent_word, Badge};
use crate::orch::OrchUiMsg;
use crate::theme::{Palette, GAP};
use crate::ui::tokens::{R_CARD, SP1, SP2};
use crate::ui::{self, Ink, Look, Role, Tone};
use dawsha_models::Maker;
use dawsha_orchestrator::{Agent, Run};
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};

/// The longest text a tooltip shows.
const TIP_MAX: usize = 1200;

pub(super) fn send(message: OrchUiMsg) -> Msg {
    Msg::OrchUi(message)
}

/// The maker of a saved agent's mark.
fn maker(agent: &Agent) -> Maker {
    match agent.kind.as_str() {
        "codex" => Maker::Codex,
        "agy" => Maker::Antigravity,
        "local" => Maker::Local,
        _ => Maker::Claude,
    }
}

pub(super) fn mark<'a>(app: &App, look: &Look, agent: &Agent) -> Element<'a, Msg> {
    super::chat_picker::mark(app, look, maker(agent))
}

/// The model's short name, or the agent's.
pub(super) fn agent_name(app: &App, agent: &Agent) -> String {
    let maker = maker(agent);
    let catalog = app.models.now();
    let found = agent.model.as_deref().and_then(|id| {
        catalog
            .models
            .iter()
            .find(|m| m.maker == maker && m.id == id)
    });
    match found {
        Some(model) => short_name(model),
        None => agent
            .model
            .clone()
            .unwrap_or_else(|| agent_word(agent).to_owned()),
    }
}

/// The agent's product name, without its model.
pub(super) fn agent_product(agent: &Agent) -> &'static str {
    match agent.kind.as_str() {
        "local" => "Local model",
        _ => kind_of(maker(agent)).label(),
    }
}

pub(super) fn tone(kind: words::Look) -> Tone {
    match kind {
        words::Look::Quiet => Tone::Muted,
        words::Look::Working => Tone::Working,
        words::Look::Asks => Tone::Needs,
        words::Look::Done => Tone::Done,
        words::Look::Failed => Tone::Error,
    }
}

pub(super) fn chip<'a>(look: &Look, badge: &Badge) -> Element<'a, Msg> {
    let mut chip = ui::chip(look, tone(badge.look), badge.word.clone()).size(ui::ChipSize::Sm);
    if badge.dot {
        chip = chip.dot();
    }
    chip.into()
}

/// `text` cut to `max` characters, with the whole of it in a tooltip when it was cut.
pub(super) fn cut_text<'a>(
    look: &Look,
    role: Role,
    ink: Ink,
    text: &str,
    max: usize,
) -> Element<'a, Msg> {
    let shown = words::cut(text, max);
    let was_cut = shown.ends_with('…') && !text.trim_end().ends_with('…');
    let words = ui::tc(look, role, ink, shown).width(Length::Fill);
    if was_cut {
        ui::tip_on(look, words, words::cut(text, TIP_MAX))
    } else {
        words.into()
    }
}

/// A block on the accent-free raised ground: the question, the result and the failure.
pub(super) fn block<'a>(
    look: &Look,
    fill: iced::Color,
    content: impl Into<Element<'a, Msg>>,
) -> Element<'a, Msg> {
    let ink = look.p.text;
    container(content)
        .width(Length::Fill)
        .padding(16)
        .style(move |_| container::Style {
            text_color: Some(ink),
            background: Some(fill.into()),
            border: iced::border::rounded(R_CARD),
            ..container::Style::default()
        })
        .into()
}

/// A speaker's line in the chat: the Orchestrator's mark, its name and what it says.
pub(super) fn says<'a>(
    app: &App,
    look: &Look,
    run: &Run,
    words: impl Into<Element<'a, Msg>>,
    under: Option<Element<'a, Msg>>,
) -> Element<'a, Msg> {
    let who = format!("Orchestrator, {}", agent_name(app, &run.planner));
    let mut body = column![
        ui::tc(look, Role::Secondary, Ink::Text3, who),
        words.into()
    ]
    .spacing(SP1)
    .width(Length::Fill);
    if let Some(under) = under {
        body = body.push(under);
    }
    row![
        container(mark(app, look, &run.planner)).padding(iced::Padding::ZERO.top(2)),
        body
    ]
    .spacing(12)
    .into()
}

/// The run the screens are about: the opened one, else the one of the focused session.
pub(super) fn shown_run(app: &App) -> Option<&Run> {
    if let Some(id) = &app.orch.open {
        return app.orch_run(id);
    }
    let session = app.panes.get(app.focused)?.snapshot.session.0;
    app.orch_run_of(session)
}

/// The page that takes the sessions' place: the morning report, or a run opened with no session to show it.
pub(super) fn page(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let look = Look::new(p);
    if let Some(run) = app.orch.morning.as_deref().and_then(|id| app.orch_run(id)) {
        return Some(morning::page(app, &look, run));
    }
    let id = app.orch.open.as_deref()?;
    let Some(run) = app.orch_run(id) else {
        return Some(page::before_the_first(app, &look));
    };
    let chat = ui::sessions::plain_card(&look, page::body(app, &look, run));
    let close = ui::icon_btn(
        &look,
        ui::icons::CLOSE,
        "Back to the sessions",
        ui::IconSize::Sm,
        false,
        Some(send(OrchUiMsg::Leave)),
    );
    let head = row![
        ui::line(&look, Role::SectionTitle, Ink::Text, "In this chat"),
        Space::new().width(Length::Fill),
        close
    ]
    .align_y(iced::Alignment::Center);
    let panel = ui::sessions::side_card(
        &look,
        head.into(),
        Space::new().into(),
        tab_body(app, p, run),
    );
    let width = app.settings.sessions.panel_width;
    Some(
        row![
            container(chat).width(Length::Fill),
            container(panel).width(Length::Fixed(width.min(app.window.width * 0.42)))
        ]
        .spacing(SP2)
        .padding(GAP)
        .height(Length::Fill)
        .into(),
    )
}
