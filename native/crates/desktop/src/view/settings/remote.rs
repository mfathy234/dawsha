//! Settings, Remote access: whether phones can reach this computer, pairing, what they may do and
//! what they did.

use crate::app::{App, Msg, RemotePhase, RemoteUiMsg};
use crate::ui::{self, Ink, Kind, Look, Role};
use chrono::{Local, TimeZone};
use iced::widget::{column, container, row, Space};

mod limits;

use iced::{alignment::Vertical, Element, Length};
pub(super) use limits::dialog;
use limits::{alerts, allowed};

const SHOWN_ACTIVITY: usize = 10;
const LINK_SHOWN: usize = 40;

fn muted<'a>(look: &Look, text: impl Into<String>) -> Element<'a, Msg> {
    ui::tc(look, Role::Secondary, Ink::Text2, text.into()).into()
}

fn act<'a>(look: &Look, kind: Kind, label: &'static str, press: Msg) -> Element<'a, Msg> {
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

const MISSING: &str = "Cloudflare Tunnel is not installed";

fn install_button<'a>(look: &Look) -> Element<'a, Msg> {
    act(
        look,
        Kind::Default,
        "Install cloudflared…",
        Msg::Remote(RemoteUiMsg::AskInstall),
    )
}

/// What the install is doing, or how it ended.
fn install_words(app: &App) -> Option<String> {
    let install = &app.remote_install;
    if install.running.is_some() {
        Some(format!(
            "{} {}",
            crate::system_words::on(
                "Installing with winget. Windows may ask for permission.",
                "Installing with Homebrew. This can take a few minutes.",
            ),
            install.progress
        ))
    } else if let Some(error) = &install.error {
        Some(error.clone())
    } else {
        install
            .installed
            .then(|| "Cloudflare Tunnel is installed.".to_owned())
    }
}

fn status<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let turn = |on| Msg::SetRemoteAccess(on);
    let off = || act(look, Kind::Default, "Turn off", turn(false));
    let again = |label| {
        act(
            look,
            Kind::Default,
            label,
            Msg::Remote(RemoteUiMsg::Reconnect),
        )
    };
    let missing = app.remote_phase == RemotePhase::Failed
        && app.remote_status.starts_with(MISSING)
        && !app.remote_install.installed;
    let (title, detail, mut actions) = match app.remote_phase {
        RemotePhase::Off => (
            "Remote Access is off",
            "Turn it on to answer your agents from your phone. It needs Cloudflare Tunnel (cloudflared) on this computer.".to_owned(),
            vec![act(look, Kind::Primary, "Turn on", turn(true))],
        ),
        RemotePhase::Connecting => (
            "Opening the tunnel",
            "Cloudflare is publishing your tunnel address. This takes a few seconds, sometimes up to a minute.".to_owned(),
            vec![off()],
        ),
        RemotePhase::Reachable => (
            crate::system_words::on("Your phone can reach this PC", "Your phone can reach this Mac"),
            if app.settings.remote_pin_email.is_empty() {
                "Dawsha pairing is required. Keep this public tunnel URL and its short-lived code private.".to_owned()
            } else {
                "Cloudflare email PIN and Dawsha pairing are both required.".to_owned()
            },
            vec![
                act(look, Kind::Ghost, "Test from here", Msg::Remote(RemoteUiMsg::Test)),
                again("Reconnect"),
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
            crate::system_words::on("Your phone cannot reach this PC. Reconnecting gives a new link, so re-scan the code.", "Your phone cannot reach this Mac. Reconnecting gives a new link, so re-scan the code.")
                .to_owned(),
            vec![again("Reconnect"), off()],
        ),
        RemotePhase::Failed => (
            "Remote Access could not start",
            app.remote_status.clone(),
            vec![act(look, Kind::Primary, "Try again", turn(true))],
        ),
    };
    let installing = app.remote_install.running.is_some();
    let offer = missing
        || app.remote_phase == RemotePhase::Off
            && crate::tunnel::is_missing()
            && !app.remote_install.installed;
    // winget is Windows' own; on a Mac without Homebrew the words say how to install it.
    let available = crate::remote_install::is_available();
    if offer && !installing && available {
        actions.insert(0, install_button(look));
    }
    let actions = iced::widget::Row::with_children(actions).spacing(ui::tokens::SP2);
    let how = (offer && !available).then(|| {
        "Install Homebrew from brew.sh and come back, or install cloudflared yourself from developers.cloudflare.com.".to_owned()
    });
    let words = install_words(app)
        .or(how)
        .map_or(detail.clone(), |extra| format!("{detail} {extra}"));
    let line =
        column![ui::t(look, Role::Label, title), muted(look, words)].spacing(ui::tokens::SP1);
    ui::card(look, column![line, actions].spacing(ui::tokens::SP3))
        .width(Length::Fill)
        .into()
}

fn connect<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let Some(url) = app.remote_public_url.as_ref() else {
        let why = if app.remote_phase == RemotePhase::Off {
            "Turn on Remote Access to get a link and a pairing code."
        } else if matches!(
            app.remote_phase,
            RemotePhase::Connecting | RemotePhase::Reconnecting
        ) {
            "Your link and pairing code appear here when the tunnel is open."
        } else if app.remote_phase == RemotePhase::Failed {
            "The link and pairing code appear here once Remote Access starts."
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
    let short = ui::shorten(&link, LINK_SHOWN);
    words = words.push(ui::tip_on(look, muted(look, short), link)).push(
        row![
            act(
                look,
                Kind::Default,
                "Copy link",
                Msg::Remote(RemoteUiMsg::CopyLink)
            ),
            act(look, Kind::Ghost, new_code, Msg::CreateRemotePairingCode),
        ]
        .spacing(ui::tokens::SP2),
    );
    card(
        look,
        "Connect a phone",
        vec![
            shown.push(words).into(),
            muted(
                look,
                match app.settings.remote_pin_email.as_str() {
                    "" => crate::system_words::on(
                        "Anyone with the link still needs a pairing code from this PC.",
                        "Anyone with the link still needs a pairing code from this Mac.",
                    )
                    .to_owned(),
                    email => format!(
                        "Cloudflare emails a PIN to {email} first, then Dawsha asks for the code."
                    ),
                },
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
    row![
        container(ui::t(look, Role::Body, label)).width(Length::Fill),
        ui::toggle(look, on, change)
    ]
    .spacing(ui::tokens::SP4)
    .align_y(Vertical::Center)
    .into()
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
        let words = column![
            ui::t(look, Role::Label, device.name.clone()),
            muted(
                look,
                format!("{} · paired {paired}", seen(device.last_seen_at))
            )
        ]
        .width(Length::Fill);
        let remove = ui::btn(look, Kind::DangerQuiet, "Remove…")
            .on_press(Msg::AskRemoveRemoteDevice(device.id.clone()));
        rows.push(
            row![words, remove]
                .spacing(ui::tokens::SP3)
                .align_y(Vertical::Center)
                .into(),
        );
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

/// The whole Remote access page: one column, as the released grid is at this page width.
pub(super) fn section<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    column![
        status(app, look),
        connect(app, look),
        connection(app, look),
        limits::pin_email(app, look),
        phones(app, look),
        allowed(app, look),
        alerts(app, look),
        recent(app, look),
    ]
    .spacing(ui::tokens::SP3)
    .into()
}
