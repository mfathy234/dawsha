//! Settings, Remote access: whether phones can reach this computer, pairing, what they may do and
//! what they did.

use crate::app::{App, Msg, RemotePhase, RemoteUiMsg};
use crate::ui::{self, Ink, Kind, Look, Role};
use chrono::{Local, TimeZone};
use iced::widget::{column, row, Space};

mod limits;

use iced::{Element, Length};
pub(super) use limits::dialog;
use limits::{alerts, allowed};

const SHOWN_ACTIVITY: usize = 10;

fn muted<'a>(look: &Look, text: impl Into<String>) -> Element<'a, Msg> {
    ui::tc(look, Role::Secondary, Ink::Text2, text.into()).into()
}

fn button<'a>(look: &Look, kind: Kind, label: &'static str, press: Msg) -> Element<'a, Msg> {
    ui::btn(look, kind, label).on_press(press).into()
}

fn card<'a>(look: &Look, title: &'static str, body: Vec<Element<'a, Msg>>) -> Element<'a, Msg> {
    let body = iced::widget::Column::with_children(body).spacing(ui::tokens::SP3);
    ui::card_headed(look, title, vec![], body)
        .width(Length::Fill)
        .into()
}

/// A moment in local time, or a dash for one that cannot be shown.
fn moment(millis: i64, format: &str) -> String {
    Local
        .timestamp_millis_opt(millis)
        .single()
        .map_or_else(|| "—".into(), |time| time.format(format).to_string())
}

fn status<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let turn = |on| Msg::SetRemoteAccess(on);
    let off = || button(look, Kind::Default, "Turn off", turn(false));
    let reconnect = || {
        button(
            look,
            Kind::Primary,
            "Reconnect",
            Msg::Remote(RemoteUiMsg::Reconnect),
        )
    };
    let (title, detail, actions) = match app.remote_phase {
        RemotePhase::Off => (
            "Remote Access is off",
            "Turn it on to answer your agents from your phone.".to_owned(),
            vec![button(look, Kind::Primary, "Turn on", turn(true))],
        ),
        RemotePhase::Connecting => (
            "Opening the tunnel",
            "Cloudflare is publishing your tunnel address. This can take up to a minute; this page updates on its own.".to_owned(),
            vec![off()],
        ),
        RemotePhase::Reachable => (
            "Your phone can reach this PC",
            "Quick Tunnel, checked on its own every minute.".to_owned(),
            vec![
                button(look, Kind::Ghost, "Test from here", Msg::Remote(RemoteUiMsg::Test)),
                button(look, Kind::Default, "Reconnect", Msg::Remote(RemoteUiMsg::Reconnect)),
                off(),
            ],
        ),
        RemotePhase::Reconnecting => (
            "Reconnecting the tunnel",
            "This gives a new link, so re-scan the code when it is ready.".to_owned(),
            vec![off()],
        ),
        RemotePhase::Dropped => (
            "The tunnel dropped",
            "Your phone cannot reach this PC. Reconnecting gives a new link, so re-scan the code."
                .to_owned(),
            vec![reconnect(), off()],
        ),
        RemotePhase::Failed => (
            "Remote Access could not start",
            app.remote_status.clone(),
            vec![button(look, Kind::Primary, "Try again", turn(true))],
        ),
    };
    let actions = iced::widget::Row::with_children(actions).spacing(ui::tokens::SP2);
    let line = ui::setting_row_flush(look, title, Some(detail), actions);
    let line = column![line].padding([0.0, ui::tokens::SP4]);
    ui::card(look, line).padding(0).width(Length::Fill).into()
}

fn connect<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let Some(url) = app.remote_public_url.as_ref() else {
        let why = if app.remote_phase == RemotePhase::Off {
            "Turn on Remote Access to get a link and a pairing code."
        } else {
            "The link is paused. Reconnect to get a new one."
        };
        return card(look, "Connect a phone", vec![muted(look, why)]);
    };
    let link = format!("{url}/dawsha/");
    let now = crate::services::now_millis();
    let code = app.remote_pairing.as_ref().and_then(|pairing| {
        let left = i64::try_from(pairing.expires_at).ok()? - now;
        (left > 0).then_some((pairing.code.as_str(), left / 1000))
    });
    let mut words = column![].spacing(ui::tokens::SP2).width(Length::Fill);
    let mut shown = row![].spacing(ui::tokens::SP4);
    match code {
        Some((code, seconds)) => {
            shown = shown.extend(ui::qr_code::qr_code(&format!("{link}#pair={code}")));
            let spaced = code.chars().map(String::from).collect::<Vec<_>>().join(" ");
            words = words
                .push(muted(look, "Scan it, or open the link and type the code"))
                .push(ui::tc(look, Role::Display, Ink::Text, spaced))
                .push(muted(
                    look,
                    format!(
                        "Expires in {}:{:02} · one phone per code",
                        seconds / 60,
                        seconds % 60
                    ),
                ));
        }
        None => words = words.push(muted(look, "No active pairing code.")),
    }
    let new_code = if code.is_some() {
        "New code"
    } else {
        "Create code"
    };
    words = words.push(muted(look, link)).push(
        row![
            button(
                look,
                Kind::Default,
                "Copy link",
                Msg::Remote(RemoteUiMsg::CopyLink)
            ),
            button(look, Kind::Ghost, new_code, Msg::CreateRemotePairingCode),
        ]
        .spacing(ui::tokens::SP2)
        .wrap(),
    );
    card(
        look,
        "Connect a phone",
        vec![
            shown.push(words).into(),
            muted(
                look,
                "Anyone with the link still needs a pairing code from this PC.",
            ),
        ],
    )
}

fn fact<'a>(look: &Look, label: &'static str, value: String) -> Element<'a, Msg> {
    row![
        muted(look, label),
        Space::new().width(Length::Fill),
        ui::t(look, Role::Secondary, value)
    ]
    .spacing(ui::tokens::SP3)
    .into()
}

fn switch<'a>(
    look: &Look,
    label: &'static str,
    on: bool,
    change: impl Fn(bool) -> Msg + 'a,
) -> Element<'a, Msg> {
    ui::setting_row_flush(look, label, None, ui::toggle(look, on, change))
}

fn active(last_seen: u64) -> bool {
    u64::try_from(crate::services::now_millis())
        .is_ok_and(|now| now.saturating_sub(last_seen) < 60_000)
}

fn link_changed(app: &App) -> String {
    let Some(at) = app.remote_link_changed else {
        return "—".into();
    };
    let day = moment(at, "%-d %b");
    let day = if day == moment(crate::services::now_millis(), "%-d %b") {
        "today".into()
    } else {
        day
    };
    let will = if app.remote_phase == RemotePhase::Dropped {
        " · will change on reconnect"
    } else {
        ""
    };
    format!("{day} {}{will}", moment(at, "%H:%M"))
}

fn connection<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let state = match app.remote_phase {
        RemotePhase::Off => "Off",
        RemotePhase::Reachable => "Reachable",
        RemotePhase::Connecting | RemotePhase::Reconnecting => "Connecting",
        RemotePhase::Dropped | RemotePhase::Failed => "Not reachable",
    };
    let online = app
        .remote_devices
        .iter()
        .filter(|device| active(device.last_seen_at))
        .map(|device| device.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let changed = link_changed(app);
    card(
        look,
        "Connection",
        vec![
            fact(look, "Status", state.into()),
            fact(look, "Tunnel", "Cloudflare Quick Tunnel".into()),
            fact(look, "Link changed", changed),
            fact(
                look,
                "Phones online",
                if online.is_empty() {
                    "none".into()
                } else {
                    online
                },
            ),
            switch(
                look,
                "Reconnect on its own when the tunnel drops",
                app.settings.remote_auto_reconnect,
                Msg::SetRemoteAutoReconnect,
            ),
            switch(
                look,
                "Tell me when the link changes, so I can re-scan",
                app.settings.remote.notify_link_change,
                |on| Msg::Remote(RemoteUiMsg::NotifyLink(on)),
            ),
        ],
    )
}

fn seen(last_seen: u64) -> String {
    if active(last_seen) {
        return "Active now".into();
    }
    let minutes = u64::try_from(crate::services::now_millis())
        .map_or(0, |now| now.saturating_sub(last_seen) / 60_000);
    match minutes {
        0 | 1 => "Last seen 1 minute ago".into(),
        2..=59 => format!("Last seen {minutes} minutes ago"),
        60..=1439 => format!("Last seen {} h ago", minutes / 60),
        _ => format!("Last seen {} days ago", minutes / 1440),
    }
}

fn phones<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let mut rows = Vec::new();
    for device in &app.remote_devices {
        let paired =
            i64::try_from(device.paired_at).map_or_else(|_| "—".into(), |at| moment(at, "%-d %b"));
        rows.push(ui::setting_row_flush(
            look,
            device.name.clone(),
            Some(format!("{} · paired {paired}", seen(device.last_seen_at))),
            ui::btn(look, Kind::DangerQuiet, "Remove…")
                .on_press(Msg::AskRemoveRemoteDevice(device.id.clone())),
        ));
    }
    if rows.is_empty() {
        rows.push(muted(look, "No phones are paired yet."));
    }
    card(look, "Phones", rows)
}

fn recent<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let mut rows = app
        .remote_activity
        .iter()
        .take(SHOWN_ACTIVITY)
        .map(|entry| {
            let at = i64::try_from(entry.at).map_or_else(|_| "—".into(), |at| moment(at, "%H:%M"));
            row![
                muted(look, at),
                ui::t(
                    look,
                    Role::Secondary,
                    format!("\u{200e}{}", crate::remote::describe(entry))
                )
            ]
            .spacing(ui::tokens::SP3)
            .into()
        })
        .collect::<Vec<Element<'a, Msg>>>();
    if rows.is_empty() {
        rows.push(muted(
            look,
            "Nothing yet. What your phones do shows up here.",
        ));
    }
    card(look, "Recent from your phones", rows)
}

/// The whole Remote access page.
pub(super) fn section<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let pair = |left, right| row![left, right].spacing(ui::tokens::SP3).into();
    let mut page = column![status(app, look)].spacing(ui::tokens::SP3);
    if app.remote_phase == RemotePhase::Off {
        page = page.push(muted(
            look,
            "Remote Access needs Cloudflare Tunnel (cloudflared) installed on this computer.",
        ));
    }
    let top: Element<'a, Msg> = pair(connect(app, look), connection(app, look));
    let bottom: Element<'a, Msg> = pair(phones(app, look), allowed(app, look));
    page.push(top)
        .push(bottom)
        .push(alerts(app, look))
        .push(recent(app, look))
        .into()
}
