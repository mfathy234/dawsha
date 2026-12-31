//! The Claude account of a session: the choice in the start dialogs, the badge in the pane's header, the question before a
//! move and the line on an account's card.

use crate::accounts_view::{AccountRow, Face, LimitBar};
use crate::app::own_account::{
    asks_to_sign_in, name_of, offered, rows, sessions_on, OwnMsg, OLD_SERVICE,
};
use crate::app::pane_menu::{list_open, Sub};
use crate::app::{App, Msg};
use crate::pane::{Kind, Pane};
use crate::theme::Palette;
use crate::ui::picker::{select_field, Choice};
use crate::ui::tokens::{SP1, SP2};
use crate::ui::{self, Ink, Look, Role};
use iced::widget::column;
use iced::Element;

/// The most room an account's name takes in a header.
const NAME: f32 = 120.0;
/// The disc in a session's row, as tall as the state beside it.
const DISC: f32 = 18.0;
/// Less of a name than this says nothing: its disc stands alone.
const NAME_LEAST: f32 = 32.0;

/// The account Claude Code itself is signed in with, when it is a saved one.
fn main_row(app: &App) -> Option<&AccountRow> {
    rows(app).iter().find(|row| row.active)
}

pub(super) fn main_name(app: &App) -> Option<String> {
    let live = || app.panel.accounts.view.as_ref()?.live_email.clone();
    main_row(app).map(|row| row.name.clone()).or_else(live)
}

/// "Main account (Work)", as the choices name it.
fn main_label(app: &App) -> String {
    main_name(app).map_or("Main account".into(), |name| {
        format!("Main account ({name})")
    })
}

/// A saved account as the choices name it, with what still has to be done.
fn own_label(app: &App, row: &AccountRow) -> String {
    if asks_to_sign_in(app, row) {
        format!("{} · sign in once", row.name)
    } else {
        row.name.clone()
    }
}

/// Every account a session can run on, by id; None is the main one.
fn choices(app: &App) -> Vec<(Option<String>, String)> {
    let own = rows(app).iter();
    std::iter::once((None, main_label(app)))
        .chain(own.map(|row| (Some(row.id.clone()), own_label(app, row))))
        .collect()
}

/// An account in the list that moves a session.
pub(crate) struct Listed {
    /// None is the main account.
    pub id: Option<String>,
    pub name: String,
    pub face: Face,
    /// The sign-in it still needs, or its fullest limit.
    pub note: Option<String>,
}

/// The accounts a session can move to: the main one, then each saved one.
pub(crate) fn listed(app: &App) -> Vec<Listed> {
    let used = |row: &AccountRow| {
        let fullest = |a: &&LimitBar, b: &&LimitBar| a.percent.total_cmp(&b.percent);
        let limit = row.limits.iter().max_by(fullest)?;
        Some(format!("{} {}%", limit.label, limit.percent.round()))
    };
    let main = main_row(app);
    let first = Listed {
        id: None,
        name: main_name(app).unwrap_or_else(|| "Main account".into()),
        face: main_face(app),
        note: main.and_then(used),
    };
    let own = rows(app).iter().map(|row| Listed {
        id: Some(row.id.clone()),
        name: row.name.clone(),
        face: row.face(),
        note: if asks_to_sign_in(app, row) {
            Some("sign in once".into())
        } else {
            used(row)
        },
    });
    std::iter::once(first).chain(own).collect()
}

/// The Account choice of a dialog that starts Claude; None while there is only one account to use.
pub(super) fn field<'a>(
    app: &App,
    look: &Look,
    chosen: Option<&str>,
    width: f32,
    on_pick: impl Fn(Option<String>) -> Msg + 'a,
) -> Option<Element<'a, Msg>> {
    if !offered(app) {
        return None;
    }
    let mut field = column![ui::t(look, Role::Secondary, "Account")].spacing(SP1);
    if !app.own.can {
        let why = format!("{OLD_SERVICE}: {} is used until then.", main_label(app));
        return Some(field.push(ui::t(look, Role::Secondary, why)).into());
    }
    let choices = choices(app)
        .into_iter()
        .map(|(id, label)| Choice::new(id.unwrap_or_default(), label))
        .collect();
    let pick = move |id: String| on_pick((!id.is_empty()).then_some(id));
    let current = chosen.unwrap_or_default();
    field = field.push(select_field(look, choices, current, width, pick));
    let note = match chosen {
        None => "Follows the account you switch to.",
        Some(id)
            if rows(app)
                .iter()
                .any(|row| row.id == id && asks_to_sign_in(app, row)) =>
        {
            "Claude asks you to sign in to it in the session, once."
        }
        Some(_) => "Only this session. Switching accounts leaves it alone.",
    };
    let note = ui::tc(look, Role::Secondary, Ink::Text3, note);
    Some(field.push(note).into())
}

/// The main account's disc, also for a login that is not saved.
fn main_face(app: &App) -> Face {
    let unsaved = || {
        let email = main_name(app).unwrap_or_else(|| "Main".into());
        Face {
            initials: ui::chip::initials(email.split('@').next().unwrap_or_default()),
            color: String::new(),
        }
    };
    main_row(app).map_or_else(unsaved, AccountRow::face)
}

/// The saved account a session runs on and what it is called; None is the main one.
fn on<'a>(app: &'a App, own: Option<&str>) -> (Option<&'a AccountRow>, String) {
    match own {
        Some(id) => (rows(app).iter().find(|row| row.id == id), name_of(app, own)),
        None => {
            let name = main_name(app).unwrap_or_else(|| "Main account".into());
            (main_row(app), name)
        }
    }
}

fn face_of(app: &App, own: Option<&str>) -> Face {
    match (own, on(app, own)) {
        (None, _) => main_face(app),
        (_, (Some(row), _)) => row.face(),
        (_, (None, _)) => Face {
            initials: "?".into(),
            color: String::new(),
        },
    }
}

/// "Work (sam@example.com)", or the email alone when that is the name.
fn whole_name(row: Option<&AccountRow>, name: &str) -> String {
    match row {
        Some(row) if row.name != row.email => format!("{name} ({})", row.email),
        _ => name.to_string(),
    }
}

/// The disc of the account a Claude session runs on, and the line that says who it is; None while there is only one account.
pub(super) fn mark<'a>(app: &App, look: &Look, pane: &Pane) -> Option<(Element<'a, Msg>, String)> {
    if pane.kind != Kind::Claude || !offered(app) {
        return None;
    }
    let own = pane.account.as_deref();
    let (row, name) = on(app, own);
    let face = face_of(app, own);
    let disc = ui::account_disc(
        look,
        face.initials,
        ui::account_tint(look, &face.color),
        DISC,
    );
    let follows = match own {
        Some(_) => "only this session",
        None => "the main account",
    };
    let who = format!("Claude account: {}, {follows}", whole_name(row, &name));
    Some((disc, who))
}

/// The account a Claude pane runs on, and its width: a button that opens the list of accounts, with as much of the name as
/// `room` allows. `open` gets the button's width.
pub(super) fn badge<'a>(
    app: &App,
    look: &Look,
    pane: &Pane,
    room: f32,
    open: impl FnOnce(f32) -> Msg,
) -> Option<(Element<'a, Msg>, f32)> {
    if pane.kind != Kind::Claude || !offered(app) {
        return None;
    }
    let own = pane.account.as_deref();
    let (row, name) = on(app, own);
    // What is wrong with the sign-in, in place of the name.
    let wrong = match own.and_then(|id| app.own.logins.get(id)) {
        Some(None) => Some(format!("Sign in to {name}")),
        Some(Some(email)) if row.is_some_and(|row| !row.email.eq_ignore_ascii_case(email)) => {
            Some(email.clone())
        }
        _ => None,
    };
    let mut tip = vec![whole_name(row, &name)];
    tip.extend(row.and_then(|row| row.plan.clone()));
    let limits = row.map_or(&[][..], |row| row.limits.as_slice());
    tip.extend(limits.iter().map(|limit| {
        let used = limit.percent.round();
        format!("{}: {used}% used. {}", limit.label, limit.reset)
    }));
    tip.push(match (own, &wrong) {
        (None, _) => "The main account: this session follows a switch.".into(),
        (Some(id), Some(_)) => match app.own.logins.get(id) {
            Some(Some(email)) => {
                format!("Signed in as {email} instead. Type /login in the session to change it.")
            }
            _ => "Not signed in yet. Type /login in the session.".into(),
        },
        (Some(_), None) => "Only this session: a switch leaves it alone.".into(),
    });
    let tint = row.map_or(look.p.text3, |row| ui::account_tint(look, &row.color));
    let shown = wrong.as_ref().unwrap_or(&name);
    let room = (room - ui::pane::account_width(Some(""))).min(NAME);
    let whole = ui::text_width(shown, Role::Secondary, None) <= room;
    let shown =
        (whole || room >= NAME_LEAST).then(|| ui::fit_width(shown, room, Role::Secondary, None));
    let width = ui::pane::account_width(shown.as_deref());
    let lit = list_open(app, Sub::Account, pane.snapshot.session.0);
    let face = (face_of(app, own).initials, tint);
    let button = ui::pane::account_button(look, face, shown, wrong.is_some(), lit, open(width));
    tip.push("Press to use another account in this session.".into());
    Some((ui::tip_on(look, button, tip.join("\n")), width))
}

/// Asks before a conversation is shared with another account.
pub(super) fn move_dialog<'a>(app: &App, p: Palette) -> Option<Element<'a, Msg>> {
    let look = &Look::new(p);
    let asked = app.own.moving.as_ref()?;
    let pane = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == asked.session)?;
    let named = |account: Option<&str>| match account {
        Some(_) => name_of(app, account),
        None => main_label(app),
    };
    let (from, to) = (named(pane.account.as_deref()), named(asked.to.as_deref()));
    let body = column![
        ui::t(
            look,
            Role::Body,
            format!(
                "{to} gets the history of this conversation, including the files Claude read. It goes on there in a copy; the original stays on {from}."
            )
        ),
        ui::t(
            look,
            Role::Secondary,
            "The session starts again in the same place. Claude then asks there too: choose “Copy to … and continue”."
        ),
    ]
    .spacing(SP2);
    let cancel = ui::btn(look, ui::Kind::Ghost, "Cancel").on_press(Msg::Own(OwnMsg::Cancel));
    let go = ui::btn(look, ui::Kind::Primary, "Move session").on_press(Msg::Own(OwnMsg::Confirm));
    let title = format!("Move this session to {to}?");
    let actions = vec![cancel.into(), go.into()];
    let dialog = ui::dialog_frame(look, title, body.into(), actions);
    Some(ui::dialog_layer(look, dialog))
}

/// What an account's card says of its own sessions; None until it has been used for one.
pub(super) fn card_line(app: &App, id: &str) -> Option<String> {
    let open = sessions_on(app, id);
    let signed_in = matches!(app.own.logins.get(id), Some(Some(_)));
    if open == 0 && !signed_in {
        return None;
    }
    let state = if signed_in {
        "signed in"
    } else {
        "waiting for a sign-in"
    };
    Some(match open {
        0 => format!("For sessions of its own: {state}"),
        n => format!("For sessions of its own: {state} · {n} open"),
    })
}
