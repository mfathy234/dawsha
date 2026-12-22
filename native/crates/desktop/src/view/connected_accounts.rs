//! Connected GitHub and Azure DevOps accounts, secret token controls and Board visibility.

use crate::app::{App, Msg};
use crate::connected_accounts_ui::{account_line, account_name, ConnectedAccountsMsg as CMsg};
use crate::theme::Palette;
use crate::ui::{self, Kind, Look, Role};
use iced::widget::{column, row};
use iced::{Element, Length};

fn message(value: CMsg) -> Msg {
    Msg::ConnectedAccounts(value)
}

fn account_card(
    app: &App,
    look: &Look,
    account: &dawsha_devops::model::AccountStatus,
) -> Element<'static, Msg> {
    let provider = match account.provider {
        dawsha_devops::model::ProviderKind::Github => "GitHub",
        dawsha_devops::model::ProviderKind::Azure => "Azure DevOps",
    };
    let scope = account.org.clone().or_else(|| {
        (account.provider == dawsha_devops::model::ProviderKind::Github
            && account.host != "github.com")
            .then(|| account.host.clone())
    });
    let title = scope.map_or_else(
        || provider.to_string(),
        |scope| format!("{provider} / {scope}"),
    );
    let mut actions = row![ui::btn(look, Kind::Default, "Check again")
        .on_press_maybe((!app.connected_accounts.busy).then(|| message(CMsg::Refresh)))]
    .spacing(ui::tokens::SP1);
    if account.has_token {
        actions = actions.push(
            ui::btn(look, Kind::Danger, "Remove saved token").on_press_maybe(
                (!app.connected_accounts.busy).then(|| message(CMsg::AskRemove(account.clone()))),
            ),
        );
    }
    if let Some(command) = account.command.as_ref() {
        actions = actions.push(
            ui::btn(look, Kind::Default, "Copy command")
                .on_press(message(CMsg::CopyCommand(command.clone()))),
        );
    }
    if account.provider == dawsha_devops::model::ProviderKind::Github || account.org.is_some() {
        actions = actions.push(
            ui::btn(look, Kind::Default, "Use a token instead").on_press_maybe(
                (!app.connected_accounts.busy).then(|| message(CMsg::UseToken(account.clone()))),
            ),
        );
    }
    let mut content = column![
        row![
            ui::t(look, Role::CardTitle, title).width(Length::Fill),
            actions.wrap()
        ]
        .spacing(ui::tokens::SP2),
        ui::t(look, Role::Body, account_line(account)),
    ]
    .spacing(ui::tokens::SP1);
    if let Some(command) = account.command.as_ref() {
        content = content.push(ui::t(look, Role::MonoSm, command.clone()));
    }
    if app
        .connected_accounts
        .token_account
        .as_ref()
        .is_some_and(|target| {
            target.provider == account.provider
                && target.host == account.host
                && target.org == account.org
        })
    {
        content = content
            .push(
                ui::field(
                    look,
                    "Personal access token",
                    app.connected_accounts.token_draft.clone(),
                )
                .secure()
                .on_input(|text| message(CMsg::TokenChanged(text))),
            )
            .push(
                row![
                    ui::btn(look, Kind::Primary, "Check and save token").on_press_maybe(
                        (!app.connected_accounts.busy).then(|| message(CMsg::SaveToken))
                    ),
                    ui::btn(look, Kind::Default, "Cancel").on_press_maybe(
                        (!app.connected_accounts.busy).then(|| message(CMsg::CancelToken))
                    ),
                ]
                .spacing(ui::tokens::SP1)
                .wrap(),
            );
    }
    ui::card(look, content).into()
}

/// The Connected accounts section rendered inside the Settings page.
pub(super) fn section(app: &App, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let state = &app.connected_accounts;
    let mut body = column![
        row![
            ui::t(&look, Role::SectionTitle, "Connected accounts").width(Length::Fill),
            ui::btn(
                &look,
                Kind::Default,
                if state.busy {
                    "Checking…"
                } else {
                    "Check again"
                }
            )
            .on_press_maybe((!state.busy).then(|| message(CMsg::Refresh)))
        ]
        .spacing(ui::tokens::SP2)
        .wrap(),
        ui::t(
            &look,
            Role::Secondary,
            "Connect GitHub and Azure DevOps. Saved tokens go only to the system credential store."
        ),
    ]
    .spacing(ui::tokens::SP2);
    if let Some(error) = state.error.as_ref() {
        body = body.push(ui::callout(&look, ui::Severity::Error, error.clone(), None));
    }
    if let Some(snapshot) = state.snapshot.as_ref() {
        for account in &snapshot.accounts {
            body = body.push(account_card(app, &look, account));
        }
        body = body.push(ui::group_header(&look, "Projects", vec![]));
        if snapshot.projects.is_empty() {
            body = body.push(ui::empty_line(&look, "No projects added yet."));
        }
        for project in &snapshot.projects {
            let visible = !app.settings.devops_hidden_project_ids.contains(&project.id);
            let project_id = project.id.clone();
            body = body.push(ui::setting_row(
                &look,
                project.name.clone(),
                Some(
                    project
                        .host
                        .clone()
                        .unwrap_or_else(|| "No supported remote".into()),
                ),
                ui::check(&look, "Show on the Board", visible, move |show| {
                    message(CMsg::ShowProject {
                        id: project_id.clone(),
                        show,
                    })
                }),
            ));
        }
    } else if state.busy {
        body = body.push(ui::loading(&look, "Checking connections…"));
    } else {
        body = body.push(ui::empty_line(
            &look,
            "Check provider connections and projects.",
        ));
    }
    let refresh_segments = [1_u64, 5, 10, 15]
        .into_iter()
        .map(|minutes| {
            ui::segment(
                format!("{minutes} min"),
                app.settings.devops_refresh_minutes == minutes,
                Msg::SetDevopsRefresh(minutes),
            )
        })
        .collect();
    body = body.push(ui::setting_row(
        &look,
        "Refresh",
        Some("Background refresh is read-only.".into()),
        ui::segmented(&look, ui::SegStyle::Accent, true, refresh_segments),
    ));
    let panel = ui::card_headed(&look, "Connected accounts", vec![], body);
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
