//! The question an agent's HTTP request waits on: who asks, where to, with what, and Allow or Deny.

use crate::app::http::agents::{HttpAgentMsg, Pending};
use crate::app::http::session;
use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Size, Tone};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, opaque, row, text::Wrapping, Space};
use iced::{Element, Length};

const WIDTH: f32 = 460.0;
const URL_HEIGHT: f32 = 112.0;
const BODY_HEIGHT: f32 = 132.0;
/// More of a body than this is cut; the request itself is sent whole.
const BODY_SHOWN: usize = 4_000;

fn agent_name(id: &str) -> &'static str {
    match id {
        "claude" => "Claude",
        "codex" => "Codex",
        "agy" => "Antigravity",
        _ => "An agent",
    }
}

fn mono(look: &Look, content: String, height: f32) -> Element<'static, Msg> {
    let text = ui::t(look, Role::MonoSm, content)
        .wrapping(Wrapping::WordOrGlyph)
        .width(Length::Fill);
    ui::tile(look, ui::Tile::Well, ui::scroll_fit(look, text, height))
        .width(Length::Fill)
        .into()
}

/// True while the Side panel's HTTP tab of the asking session is open, which asks in place.
fn asked_in_side_panel(app: &App, pending: &Pending) -> bool {
    app.layout == crate::app::Layout::Panel
        && app.side_shown(app.sessions_room())
        && !app.show_settings
        && app.recording_replay.is_none()
        && app.settings.sessions.panel_tab == crate::sessions_prefs::SideTab::Http
        && app
            .panes
            .get(app.focused)
            .is_some_and(|pane| pane.snapshot.session.0.to_string() == pending.approval.pane_id)
}

/// Whether the saved request's authorization reads a value from this computer's secret store.
fn uses_keychain(app: &App, ask: &dawsha_http::agent::Approval) -> bool {
    let folder = Some(ask.project.clone());
    let Some(workspace) = session::workspace(&app.http, &folder) else {
        return false;
    };
    let secret = workspace["environments"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|environment| environment["id"] == workspace["activeEnvironmentId"])
        .filter_map(|environment| environment["variables"].as_array())
        .chain(workspace["globals"].as_array())
        .flatten()
        .filter(|variable| variable["type"] == "secret")
        .filter_map(|variable| variable["key"].as_str())
        .collect::<Vec<_>>();
    let name = ask.request_name.as_deref();
    workspace["collections"]
        .as_array()
        .into_iter()
        .flatten()
        .find_map(|collection| {
            let request = collection["requests"]
                .as_object()?
                .values()
                .find(|request| request["name"].as_str() == name)?;
            let inherits = request["auth"]["type"] == "inherit";
            Some(if inherits {
                &collection["auth"]
            } else {
                &request["auth"]
            })
        })
        .is_some_and(|auth| {
            let text = auth.to_string();
            secret
                .iter()
                .any(|key| text.contains(&format!("{{{{{key}}}}}")))
                || auth["type"] == "oauth2"
                    && auth["tokenVariable"]
                        .as_str()
                        .is_some_and(|key| secret.contains(&key))
        })
}

/// The prompt for the oldest waiting request, in the bottom-right corner.
pub(super) fn layer(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    let (pending, waiting) = app.http_agents.hub.front()?;
    if asked_in_side_panel(app, &pending) {
        return None;
    }
    let more = if waiting > 1 {
        format!("{} more waiting", waiting - 1)
    } else {
        String::new()
    };
    let look = Look::new(p);
    let id = pending.id;
    let card = ui::floating_card(
        &look,
        question(app, &look, pending, more, true, false),
        WIDTH,
    );
    let card = keyed(app, &look, id, card, ui::tokens::R_CARD);
    Some(
        container(crate::ui::focus::layer(opaque(card)))
            .padding(ui::tokens::SP4)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Right)
            .align_y(Vertical::Bottom)
            .into(),
    )
}

/// The card, holding the keyboard once it is pressed.
pub(in crate::view) fn keyed(
    app: &App,
    look: &Look,
    id: u64,
    card: Element<'static, Msg>,
    radius: f32,
) -> Element<'static, Msg> {
    ui::key_card::key_card(
        card,
        app.http_agents.keys == Some(id),
        (look.p.accent, radius),
        Msg::HttpAgents(HttpAgentMsg::Keyboard(id, true)),
        Msg::HttpAgents(HttpAgentMsg::Keyboard(id, false)),
    )
}

/// The question itself with its answers. `can_allow` is off for a request that is not at the front of the queue.
pub(in crate::view) fn question(
    app: &App,
    look: &Look,
    pending: Pending,
    more: String,
    can_allow: bool,
    can_edit: bool,
) -> Element<'static, Msg> {
    let id = pending.id;
    let ask = pending.approval;
    let folder = std::path::Path::new(&ask.project).file_name().map_or_else(
        || ask.project.clone(),
        |name| name.to_string_lossy().into_owned(),
    );
    let head = column![
        ui::t(
            look,
            Role::CardTitle,
            format!("{} wants to send a request", agent_name(&ask.agent)),
        )
        .width(Length::Fill),
        row![
            ui::tc(look, Role::Caption, Ink::Text2, ui::fit_text(&folder, 34)),
            Space::new().width(Length::Fill),
            ui::chip::<Msg>(look, Tone::Needs, ui::fit_text(&ask.environment_name, 30)),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center),
    ]
    .spacing(ui::tokens::SP1);
    let mut body = column![
        head,
        row![ui::method_chip::<Msg>(look, ask.method.clone())],
        mono(look, ask.url.clone(), URL_HEIGHT),
    ]
    .spacing(ui::tokens::SP2);
    if !ask.body_preview.is_empty() {
        let mut shown: String = ask.body_preview.chars().take(BODY_SHOWN).collect();
        if shown.len() < ask.body_preview.len() {
            shown.push_str("\n… (more not shown)");
        }
        body = body.push(mono(look, shown, BODY_HEIGHT));
    }
    if let Some(name) = &ask.request_name {
        let keychain = if uses_keychain(app, &ask) {
            " · auth from keychain"
        } else {
            ""
        };
        body = body.push(ui::tc(
            look,
            Role::Caption,
            Ink::Text2,
            format!("From: {}{keychain}", ui::fit_text(name, 60)),
        ));
    }
    if ask.environment_id.is_some() {
        body = body.push(ui::check(
            look,
            format!(
                "Always allow writes on {}",
                ui::fit_text(&ask.environment_name, 30)
            ),
            app.http_agents.remember == Some(id),
            move |on| Msg::HttpAgents(HttpAgentMsg::Remember(id, on)),
        ));
    }
    let answer = |kind, label: &'static str, message: Option<HttpAgentMsg>| {
        ui::btn(look, kind, label)
            .consent(id)
            .size(Size::Sm)
            .on_press_maybe(message.map(Msg::HttpAgents))
    };
    let edit = can_edit.then(|| {
        ui::tip_on(
            look,
            answer(Kind::Ghost, "Edit first", Some(HttpAgentMsg::EditFirst(id))),
            "Denies this request and opens a copy for you to change and send.",
        )
    });
    if !more.is_empty() {
        body = body.push(ui::tc(look, Role::Caption, Ink::Text2, more));
    }
    let answers = row![]
        .push(edit)
        .push(answer(Kind::Default, "Deny", Some(HttpAgentMsg::Deny(id))).hint("Esc"))
        .push(
            answer(
                Kind::Primary,
                "Allow",
                can_allow.then_some(HttpAgentMsg::Allow(id)),
            )
            .hint("Enter"),
        )
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center)
        .wrap()
        .vertical_spacing(ui::tokens::SP2);
    body = body.push(container(answers).align_right(Length::Fill));
    body.into()
}
