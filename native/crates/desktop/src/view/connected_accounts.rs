//! Connected GitHub and Azure DevOps accounts, secret token controls and Board visibility.

use super::stops::Stops;
use crate::app::settings_screen::SettingsMsg;
use crate::app::{App, Msg};
use crate::connected_accounts_ui::{
    account_actions, account_line, account_name, AccountAction, ConnectedAccountsMsg as CMsg,
};
use crate::theme::Palette;
use crate::ui::{self, Kind, Look, Role};
use dawsha_devops::model::{AccountStatus, ProviderKind};
use iced::widget::{column, row, Space};
use iced::{Element, Length};

const TOKEN_FIELD: &str = "connected-token";
const REFRESH_MINUTES: [u64; 4] = [1, 5, 10, 15];

fn interval(minutes: u64) -> String {
    if minutes == 1 {
        "Every 1 minute".into()
    } else {
        format!("Every {minutes} minutes")
    }
}

fn message(value: CMsg) -> Msg {
    Msg::ConnectedAccounts(value)
}

fn action_message(action: AccountAction, account: &AccountStatus) -> CMsg {
    match action {
        AccountAction::CopyCommand => {
            CMsg::CopyCommand(account.command.clone().unwrap_or_default())
        }
        AccountAction::UseToken => CMsg::UseToken(account.clone()),
        AccountAction::RemoveToken => CMsg::AskRemove(account.clone()),
    }
}

fn same_account(left: &AccountStatus, right: &AccountStatus) -> bool {
    left.provider == right.provider && left.host == right.host && left.org == right.org
}

fn title_of(account: &AccountStatus) -> String {
    let provider = match account.provider {
        ProviderKind::Github => "GitHub",
        ProviderKind::Azure => "Azure DevOps",
    };
    let scope = account.org.clone().or_else(|| {
        (account.provider == ProviderKind::Github && account.host != "github.com")
            .then(|| account.host.clone())
    });
    scope.map_or_else(
        || provider.to_string(),
        |scope| format!("{provider} / {scope}"),
    )
}

/// One account: who it is and how it stands, its one action, and the rest behind a menu.
fn account_row(
    app: &App,
    look: &Look,
    account: &AccountStatus,
    stops: &Stops,
) -> Element<'static, Msg> {
    let state = &app.connected_accounts;
    let idle = !state.busy;
    let (main, more) = account_actions(account);
    let mut status = account_line(account);
    if let Some(at) = &state.checked_at {
        status = format!("{status} · Last checked at {at}");
    }
    let mut words = column![
        ui::t(look, Role::Label, title_of(account)),
        ui::t(look, Role::Secondary, status),
    ]
    .spacing(ui::tokens::SP1);
    if let Some(command) = account.command.as_ref() {
        words = words.push(ui::t(look, Role::MonoSm, command.clone()));
    }
    let mut head = row![words.width(Length::Fill)]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
    if let Some(action) = main {
        let press = (idle || action == AccountAction::CopyCommand)
            .then(|| message(action_message(action, account)));
        let button = ui::btn(look, Kind::Default, action.label()).on_press_maybe(press.clone());
        head = head.push(stops.stop(look, button, press));
    }
    let listed = state
        .menu_for
        .as_ref()
        .is_some_and(|open| same_account(open, account));
    if !more.is_empty() {
        let press = Some(message(CMsg::ToggleMenu(account.clone())));
        let button = ui::icon_btn(
            look,
            ui::icons::MORE,
            "More actions",
            ui::IconSize::Md,
            listed,
            press.clone(),
        );
        head = head.push(stops.stop(look, button, press));
    }
    let mut content = column![head].spacing(ui::tokens::SP2);
    if listed {
        let mut rest = row![Space::new().width(Length::Fill)].spacing(ui::tokens::SP2);
        for action in more {
            let press = idle.then(|| message(action_message(action, account)));
            let button = ui::btn(look, Kind::Ghost, action.label()).on_press_maybe(press.clone());
            rest = rest.push(stops.stop(look, button, press));
        }
        content = content.push(rest);
    }
    if state
        .token_account
        .as_ref()
        .is_some_and(|target| same_account(target, account))
    {
        let field = ui::field(
            look,
            "Personal access token",
            state.token_draft.expose().to_string(),
        )
        .id(iced::widget::Id::new(TOKEN_FIELD))
        .secure()
        .on_input(|text| message(CMsg::TokenChanged(text.into())))
        .on_submit(message(CMsg::SaveToken));
        let save = idle.then(|| message(CMsg::SaveToken));
        let cancel = idle.then(|| message(CMsg::CancelToken));
        content = content
            .push(stops.stop(
                look,
                field,
                Some(Msg::SettingsScreen(SettingsMsg::FocusId(TOKEN_FIELD))),
            ))
            .push(
                row![
                    stops.stop(
                        look,
                        ui::btn(look, Kind::Primary, "Check and save token")
                            .on_press_maybe(save.clone()),
                        save,
                    ),
                    stops.stop(
                        look,
                        ui::btn(look, Kind::Default, "Cancel").on_press_maybe(cancel.clone()),
                        cancel,
                    ),
                ]
                .spacing(ui::tokens::SP2),
            );
        if let Some(error) = state.error.as_ref() {
            content = content.push(ui::callout(look, ui::Severity::Error, error.clone(), None));
        }
    }
    ruled(look, content)
}

/// A row of the accounts card, ruled off from the one under it.
fn ruled(look: &Look, content: impl Into<Element<'static, Msg>>) -> Element<'static, Msg> {
    inset(column![content.into(), ui::seam(look)].spacing(ui::tokens::SP2))
}

/// A title and its sentence with the control at the end, spaced as an account's words are.
fn described(
    look: &Look,
    title: String,
    detail: String,
    control: impl Into<Element<'static, Msg>>,
) -> Element<'static, Msg> {
    let words = column![
        ui::t(look, Role::Label, title),
        ui::t(look, Role::Secondary, detail),
    ]
    .spacing(ui::tokens::SP1);
    row![words.width(Length::Fill), control.into()]
        .spacing(ui::tokens::SP4)
        .align_y(iced::Alignment::Center)
        .into()
}

/// Stands content where the card's setting rows have theirs.
fn inset(content: impl Into<Element<'static, Msg>>) -> Element<'static, Msg> {
    iced::widget::container(content)
        .width(Length::Fill)
        .padding(iced::Padding::from([0.0, ui::tokens::SP4]))
        .into()
}

/// The Connected accounts section rendered inside the Settings page.
pub fn section(app: &App, p: Palette) -> Element<'static, Msg> {
    stopped_section(app, p, &Stops::new(None))
}

/// [`section`] with its keyboard stops.
pub(super) fn stopped_section(app: &App, p: Palette, stops: &Stops) -> Element<'static, Msg> {
    let look = Look::new(p);
    let state = &app.connected_accounts;
    let press = (!state.busy).then(|| message(CMsg::Refresh));
    let check = ui::btn(
        &look,
        Kind::Ghost,
        if state.busy {
            "Checking…"
        } else {
            "Check again"
        },
    )
    .size(ui::Size::Sm)
    .on_press_maybe(press.clone());
    let check = stops.stop(&look, check, press);
    let mut body = column![inset(ui::t(
        &look,
        Role::Secondary,
        "Saved tokens go only to the system credential store."
    ))]
    .spacing(ui::tokens::SP2);
    if let Some(error) = state
        .error
        .as_ref()
        .filter(|_| state.token_account.is_none())
    {
        body = body.push(inset(ui::callout(
            &look,
            ui::Severity::Error,
            error.clone(),
            None,
        )));
    }
    if let Some(note) = state.snapshot.as_ref().and_then(|data| data.note.clone()) {
        body = body.push(inset(ui::callout(&look, ui::Severity::Info, note, None)));
    }
    if let Some(snapshot) = state.snapshot.as_ref() {
        for account in &snapshot.accounts {
            body = body.push(account_row(app, &look, account, stops));
        }
        body = body.push(
            iced::widget::container(ui::group_header(&look, "Projects on the Board", vec![]))
                .padding(iced::Padding {
                    left: ui::tokens::SP1,
                    ..iced::Padding::ZERO
                }),
        );
        if snapshot.projects.is_empty() {
            body = body.push(inset(ui::empty_line(&look, "No projects added yet.")));
        }
        for project in &snapshot.projects {
            let visible = !app.settings.devops_hidden_project_ids.contains(&project.id);
            let project_id = project.id.clone();
            let control = stops.stop(
                &look,
                ui::toggle(&look, visible, move |show| {
                    message(CMsg::ShowProject {
                        id: project_id.clone(),
                        show,
                    })
                }),
                Some(message(CMsg::ShowProject {
                    id: project.id.clone(),
                    show: !visible,
                })),
            );
            let host = project
                .host
                .clone()
                .unwrap_or_else(|| "No supported remote".into());
            body = body.push(ruled(
                &look,
                described(&look, project.name.clone(), host, control),
            ));
        }
    } else if state.busy {
        body = body.push(inset(ui::loading(&look, "Checking connections…")));
    } else {
        body = body.push(inset(ui::empty_line(
            &look,
            "Check provider connections and projects.",
        )));
    }
    let minutes = app.settings.devops_refresh_minutes;
    let open = app.settings_screen.refresh_menu;
    let menu = open.then(|| {
        let items = REFRESH_MINUTES
            .iter()
            .map(|choice| {
                ui::menu_item(
                    &look,
                    ui::Lead::None,
                    interval(*choice),
                    None,
                    *choice == minutes,
                    Some(Msg::SettingsScreen(SettingsMsg::Refresh(*choice))),
                )
            })
            .collect();
        ui::dropdown_panel(&look, 200.0, items)
    });
    let trigger = ui::btn(&look, Kind::Default, interval(minutes))
        .trailing(ui::icons::CHEVRON_DOWN)
        .on_press(Msg::SettingsScreen(SettingsMsg::RefreshMenu(!open)));
    body = body.push(inset(described(
        &look,
        "Refresh".into(),
        "Background refresh is read-only. Dawsha asks before posting a review, commenting, resolving a thread or rerunning a pipeline.".into(),
        stops.stop(
            &look,
            ui::dropdown(
                trigger,
                menu,
                Msg::SettingsScreen(SettingsMsg::RefreshMenu(false)),
            ),
            // With the keyboard, Enter takes the next interval.
            Some(Msg::SettingsScreen(SettingsMsg::Refresh(
                REFRESH_MINUTES[REFRESH_MINUTES
                    .iter()
                    .position(|each| *each == minutes)
                    .map_or(0, |at| (at + 1) % REFRESH_MINUTES.len())],
            ))),
        ),
    )));
    let panel = ui::card_rows(&look, "Accounts", vec![check], body);
    if let Some(account) = state.remove_account.as_ref() {
        let confirm = ui::confirm(
            &look,
            ui::Verb::Remove,
            "saved token",
            &account_name(account),
            "will be removed. Dawsha will use the CLI connection after removal.",
            message(CMsg::ConfirmRemove),
            message(CMsg::CancelRemove),
        );
        ui::modal(&look, panel, confirm, message(CMsg::CancelRemove))
    } else {
        panel.into()
    }
}
