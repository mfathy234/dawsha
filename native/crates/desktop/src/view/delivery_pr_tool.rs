//! The Pull request tool: the current branch's pull request, or the form that opens one.

use super::delivery::act;
use crate::app::Msg;
use crate::delivery_ui::{DeliveryMsg as Dm, DeliveryState};
use crate::ui::{self, Kind, Look, Role};
use iced::widget::{column, row, Space};
use iced::{Element, Length};

/// The tool page. A draft written for another project is neither shown nor sent.
pub(super) fn page<'a>(state: &'a DeliveryState, current: &str, look: &Look) -> Element<'a, Msg> {
    let tool = &state.pr_tool;
    let mut body = column![row![
        ui::t(look, Role::PageTitle, "Pull request"),
        Space::new().width(Length::Fill),
        ui::btn(look, Kind::Default, "Check again")
            .on_press_maybe((!tool.busy).then_some(act(Dm::OpenPrTool))),
        ui::btn(look, Kind::Default, "Back to pull requests").on_press(act(Dm::ClosePrTool)),
    ]
    .spacing(ui::tokens::SP2)
    .wrap(),]
    .spacing(ui::tokens::SP3);
    if let Some(message) = &tool.notice {
        body = body.push(ui::callout(look, ui::Severity::Info, message.clone(), None));
    }
    if let Some((message, url)) = &tool.created {
        let open = url.is_some().then(|| {
            ui::btn(look, Kind::Default, "Open in browser")
                .on_press(act(Dm::OpenCreated))
                .into()
        });
        body = body.push(ui::callout(look, ui::Severity::Info, message.clone(), open));
    }
    if !tool.folder.is_empty() && tool.folder != current {
        let owner = crate::recent::label(&tool.folder);
        body = body
            .push(ui::t(
                look,
                Role::Secondary,
                format!("This draft was written for {owner}. Switch back to that project to open it, or discard it."),
            ))
            .push(
                ui::btn(look, Kind::DangerQuiet, format!("Discard the draft for {owner}"))
                    .on_press(act(Dm::DiscardPrDraft)),
            );
        return ui::page(look, body);
    }
    match tool.overview.as_ref() {
        None if tool.busy => body = body.push(ui::loading(look, "Reading the pull request…")),
        None => {
            body = body.push(ui::empty_line(
                look,
                "Check the current branch for a pull request.",
            ))
        }
        Some(dawsha_devops::flow::Overview::Unavailable { message, .. })
        | Some(dawsha_devops::flow::Overview::Failed { message }) => {
            body = body.push(ui::callout(
                look,
                ui::Severity::Warning,
                message.clone(),
                None,
            ));
        }
        Some(dawsha_devops::flow::Overview::Ready {
            branch,
            remote,
            pr: None,
            ..
        }) => {
            body = body.push(ui::t(
                look,
                Role::Secondary,
                format!("No pull request for {branch} yet (remote {remote})."),
            ));
            body = body
                .push(
                    ui::field(look, "Title", tool.title.clone())
                        .on_input(|text| act(Dm::PrTitle(text))),
                )
                .push(ui::tc(
                    look,
                    Role::Label,
                    crate::ui::Ink::Text2,
                    "Description",
                ))
                .push(ui::code_editor(
                    look,
                    &tool.body_editor,
                    |action| act(Dm::PrBodyEdit(action)),
                    180.0,
                ))
                .push(
                    ui::field(look, "Base branch (optional)", tool.base.clone())
                        .on_input(|text| act(Dm::PrBase(text))),
                );
            body = body.push(ui::check(look, "Draft", tool.draft, |on| {
                act(Dm::PrDraft(on))
            }));
            body = body.push(
                ui::btn(look, Kind::Primary, "Open pull request")
                    .on_press_maybe((!tool.busy).then_some(act(Dm::CreatePr))),
            );
        }
        Some(dawsha_devops::flow::Overview::Ready {
            branch,
            remote,
            pr: Some(pr),
            checks,
            comments,
        }) => {
            body = body
                .push(ui::t(
                    look,
                    Role::PageTitle,
                    format!("#{} {}", pr.number, pr.title),
                ))
                .push(ui::t(
                    look,
                    Role::Secondary,
                    format!("{} into {} · {} · {}", pr.head, pr.base, branch, remote),
                ))
                .push(ui::t(look, Role::MonoSm, pr.url.clone()));
            if !pr.review_decision.is_empty() {
                body = body.push(ui::t(
                    look,
                    Role::Secondary,
                    format!(
                        "Review: {}",
                        pr.review_decision.replace('_', " ").to_lowercase()
                    ),
                ));
            }
            let mut check_rows =
                column![ui::t(look, Role::Label, "Checks")].spacing(ui::tokens::SP1);
            if checks.is_empty() {
                check_rows = check_rows.push(ui::empty_line(look, "No checks reported."));
            }
            for check in checks {
                check_rows = check_rows.push(ui::t(
                    look,
                    Role::Body,
                    dawsha_devops::prflow::check_line(check),
                ));
            }
            body = body.push(ui::card(look, check_rows));
            let mut comment_rows =
                column![ui::t(look, Role::Label, "Review comments")].spacing(ui::tokens::SP1);
            if comments.is_empty() {
                comment_rows = comment_rows.push(ui::empty_line(look, "No review comments."));
            }
            for comment in comments {
                comment_rows = comment_rows.push(ui::t(
                    look,
                    Role::Body,
                    dawsha_devops::prflow::comment_line(comment),
                ));
            }
            body = body.push(ui::card(look, comment_rows));
        }
    }
    ui::page(look, body)
}
