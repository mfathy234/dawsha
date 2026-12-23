//! The Files panel's Pull request tab.

use super::files_side_tools::{act, inset, muted, scrolled};
use crate::app::{App, Msg};
use crate::files_ui::ToolTabMsg as T;
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role};
use dawsha_devops::flow::Overview;
use dawsha_devops::prflow::{MergeMethod, PrCheck, PrComment, PrInfo};
use iced::widget::{column, container, row};
use iced::{Alignment, Element, Length};

fn checks_summary(checks: &[PrCheck]) -> String {
    if checks.is_empty() {
        return "No checks reported.".to_string();
    }
    let count = |bucket: &str| checks.iter().filter(|check| check.bucket == bucket).count();
    let (failing, pending) = (count("fail"), count("pending"));
    let mut parts = Vec::new();
    if failing > 0 {
        parts.push(format!("{failing} failing"));
    }
    if pending > 0 {
        parts.push(format!("{pending} running"));
    }
    parts.push(format!("{} other", checks.len() - failing - pending));
    parts.join(", ")
}

/// Why the pull request cannot be merged now, if it cannot.
fn merge_note(info: &PrInfo) -> Option<String> {
    if info.state != "OPEN" {
        Some(format!(
            "This pull request is {}.",
            info.state.to_lowercase()
        ))
    } else if info.is_draft {
        Some("This is a draft. Mark it ready on GitHub to merge.".to_string())
    } else if info.mergeable == "CONFLICTING" {
        Some("It has conflicts with the base branch.".to_string())
    } else {
        None
    }
}

fn pr_row<'a>(
    look: &Look,
    state: String,
    ink: Ink,
    text: String,
    message: Msg,
) -> Element<'a, Msg> {
    ui::list_row(look, text)
        .lead(ui::Lead::Element(
            container(ui::line(look, Role::Caption, ink, state))
                .width(Length::Fixed(96.0))
                .clip(true)
                .into(),
        ))
        .compact()
        .on_press(message)
        .into()
}

fn check_row<'a>(look: &Look, check: &PrCheck) -> Element<'a, Msg> {
    let (state, ink) = match check.bucket.as_str() {
        "fail" => ("Failed", Ink::Danger),
        "pass" => ("Passed", Ink::Text3),
        "pending" => ("Running", Ink::Text3),
        _ => ("Skipped", Ink::Text3),
    };
    let name = if check.workflow.is_empty() {
        check.name.clone()
    } else {
        format!("{} / {}", check.workflow, check.name)
    };
    pr_row(
        look,
        state.to_string(),
        ink,
        name,
        act(T::Open(check.link.clone())),
    )
}

fn comment_row<'a>(look: &Look, comment: &PrComment) -> Element<'a, Msg> {
    let place = match &comment.path {
        Some(path) => {
            let name = path.rsplit('/').next().unwrap_or(path);
            match comment.line {
                Some(line) => format!("{name}:{line}"),
                None => name.to_string(),
            }
        }
        None => "Review".to_string(),
    };
    let message = match (&comment.path, comment.line) {
        (Some(path), Some(line)) => act(T::OpenComment(path.clone(), line)),
        _ => act(T::Open(comment.url.clone())),
    };
    let words = comment
        .body
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    pr_row(
        look,
        place,
        Ink::Text3,
        format!("{}: {words}", comment.author),
        message,
    )
}

pub(super) fn pull_request(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let pr = &app.files.pr;
    let again = ui::btn(&look, Kind::Ghost, "Check again")
        .size(ui::Size::Sm)
        .on_press_maybe((!pr.reading).then(|| act(T::Read)));
    let mut body = column![];
    if let Some(notice) = &pr.notice {
        body = body.push(inset(muted(&look, notice.clone())));
    }
    match &pr.overview {
        None => {
            body = body.push(inset(muted(&look, "Reading the pull request\u{2026}")));
        }
        Some(Overview::Unavailable { message, .. }) | Some(Overview::Failed { message }) => {
            body = body
                .push(inset(muted(&look, message.clone())))
                .push(inset(again));
        }
        Some(Overview::Ready {
            branch, pr: None, ..
        }) => {
            body = body
                .push(inset(muted(
                    &look,
                    format!("No pull request for {branch} yet."),
                )))
                .push(inset(
                    ui::field(&look, "Title", pr.title.clone())
                        .on_input(|text| act(T::Title(text))),
                ))
                .push(inset(
                    ui::field(&look, "What changed and why", pr.body.clone())
                        .on_input(|text| act(T::Body(text))),
                ))
                .push(inset(
                    row![
                        container(
                            ui::field(&look, "Default branch", pr.base.clone())
                                .on_input(|text| act(T::Base(text)))
                        )
                        .width(Length::Fixed(220.0)),
                        ui::check(&look, "Draft", pr.draft, |on| act(T::Draft(on))),
                        ui::btn(&look, Kind::Primary, "Open pull request")
                            .size(ui::Size::Sm)
                            .on_press_maybe((!pr.busy).then(|| act(T::Create))),
                    ]
                    .spacing(ui::tokens::SP3)
                    .align_y(Alignment::Center),
                ));
        }
        Some(Overview::Ready {
            pr: Some(info),
            checks,
            comments,
            ..
        }) => {
            let feedback =
                comments.len() + checks.iter().filter(|check| check.bucket == "fail").count();
            let note = merge_note(info);
            let title = ui::list_row(&look, format!("#{} {}", info.number, info.title))
                .compact()
                .on_press(act(T::Open(info.url.clone())));
            let send = ui::btn(
                &look,
                Kind::Default,
                if feedback == 0 {
                    "Nothing to send"
                } else {
                    "Send feedback to agent"
                },
            )
            .size(ui::Size::Sm)
            .on_press_maybe((feedback > 0).then(|| act(T::Send(None))));
            let method = pr.method.unwrap_or(MergeMethod::Squash);
            let methods = ui::segmented(
                &look,
                ui::SegStyle::Quiet,
                true,
                [
                    (MergeMethod::Squash, "Squash"),
                    (MergeMethod::Merge, "Merge commit"),
                    (MergeMethod::Rebase, "Rebase"),
                ]
                .into_iter()
                .map(|(kind, label)| ui::segment(label, method == kind, act(T::Method(kind))))
                .collect(),
            );
            let controls = row![send, again]
                .spacing(ui::tokens::SP2)
                .align_y(Alignment::Center);
            let merge = row![
                methods,
                ui::btn(&look, Kind::Default, "Merge\u{2026}")
                    .size(ui::Size::Sm)
                    .on_press_maybe((note.is_none() && !pr.busy).then(|| act(T::Merge))),
            ]
            .spacing(ui::tokens::SP2)
            .align_y(Alignment::Center);
            let status = if info.state != "OPEN" {
                if info.state == "MERGED" {
                    "Merged"
                } else {
                    "Closed"
                }
            } else if info.is_draft {
                "Draft"
            } else {
                "Open"
            };
            let mut status = format!("{status}, {} into {}", info.head, info.base);
            if !info.review_decision.is_empty() {
                status.push_str(", ");
                status.push_str(&info.review_decision.replace('_', " ").to_lowercase());
            }
            body = body
                .push(title)
                .push(inset(muted(&look, status)))
                .push(inset(controls))
                .push(inset(merge));
            if let Some(note) = note {
                body = body.push(inset(muted(&look, note)));
            }
            body = body
                .push(inset(ui::t(&look, Role::Label, "Checks")))
                .push(inset(muted(&look, checks_summary(checks))));
            let failed = checks.iter().filter(|check| check.bucket == "fail");
            let rest = checks.iter().filter(|check| check.bucket != "fail");
            for check in failed.chain(rest) {
                body = body.push(check_row(&look, check));
            }
            body = body
                .push(inset(ui::t(&look, Role::Label, "Review comments")))
                .push(inset(muted(
                    &look,
                    match comments.len() {
                        0 => "No review comments.".to_string(),
                        1 => "1 comment".to_string(),
                        count => format!("{count} comments"),
                    },
                )));
            for comment in comments {
                body = body.push(comment_row(&look, comment));
            }
        }
    }
    scrolled(&look, body)
}
